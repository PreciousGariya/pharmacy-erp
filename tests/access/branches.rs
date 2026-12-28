use app::modules::users::User;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::support::tenant;

#[laravel::test]
async fn an_admin_manages_branches_and_each_change_is_audited(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;

    let created = app
        .post("/api/v1/branches")
        .acting_as(&asha.admin)
        .json(json!({ "code": "north", "name": "North", "tenant_id": 999 }))
        .await;
    created.assert_created().assert_json_path("data.code", "NORTH");
    let id = created.json()["data"]["id"].as_i64().unwrap();
    app.assert_database_has("branches", json!({ "id": id, "tenant_id": asha.tenant.id }))
        .await;

    app.post("/api/v1/branches")
        .acting_as(&asha.admin)
        .json(json!({ "code": "NORTH", "name": "Again" }))
        .await
        .assert_unprocessable()
        .assert_json_path("field_errors.code.0", "A branch with this code already exists.");

    app.patch(format!("/api/v1/branches/{id}"))
        .acting_as(&asha.admin)
        .header("x-request-id", "test-request-1")
        .json(json!({ "status": "inactive" }))
        .await
        .assert_ok()
        .assert_json_path("data.name", "North");

    app.assert_database_has(
        "audit_events",
        json!({
            "action": "branch.updated", "tenant_id": asha.tenant.id, "actor_user_id": asha.admin.id,
            "target_id": id, "request_id": "test-request-1",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn members_without_the_permission_cant_manage_branches(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let (cashier, _) = asha.member("Cashier", None).await?;

    app.post("/api/v1/branches")
        .acting_as(&cashier)
        .json(json!({ "code": "X", "name": "X" }))
        .await
        .assert_forbidden();
    app.patch(format!("/api/v1/branches/{}", asha.branch.id))
        .acting_as(&cashier)
        .json(json!({ "name": "X" }))
        .await
        .assert_forbidden();

    Ok(())
}

/// The smallest PNG: one transparent dot.
const DOT: &[u8] = &[
    0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0,
    0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 10, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0d, 0x0a,
    0x2d, 0xb4, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
];

#[laravel::test]
async fn an_admin_keeps_the_company_profile_and_only_members_see_its_logo(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let (asha, birch) = (tenant("asha").await?, tenant("birch").await?);
    let (cashier, _) = asha.member("Cashier", Some(&asha.branch)).await?;
    let send = async |user: &User, body: Value| app.put("/api/v1/company").acting_as(user).json(body).await;
    let profile = json!({
        "name": "Asha Medicals", "legal_name": "Asha Healthcare Private Limited", "address": "1 Demo Road",
        "email": "care@asha.example", "gstin": "27abcde1234f1z5", "pan": "abcde1234f", "invoice_note": "Thank you",
    });
    send(&asha.admin, profile.clone())
        .await
        .assert_ok()
        .assert_json_path("data.gstin", "27ABCDE1234F1Z5")
        .assert_json_path("data.pan", "ABCDE1234F")
        .assert_json_path("data.logo_id", json!(null));
    send(&cashier, profile.clone()).await.assert_forbidden();
    for (field, wrong) in [
        ("gstin", "27ABC"),
        ("pan", "ABCDE12345"),
        ("email", "nobody"),
        ("name", ""),
    ] {
        let mut body = profile.clone();
        body[field] = json!(wrong);
        let refused = send(&asha.admin, body).await;
        refused.assert_unprocessable();
        assert!(refused.json()["field_errors"][field].is_array(), "{field}");
    }

    let upload = async |user: &User, bytes: &[u8]| {
        app.post("/api/v1/company/logo")
            .acting_as(user)
            .attach("logo", Attachment::from_data(bytes.to_vec(), "logo.png"))
            .await
    };
    upload(&asha.admin, b"<svg onload='alert(1)'/>")
        .await
        .assert_unprocessable();
    upload(&cashier, DOT).await.assert_forbidden();
    let logo = upload(&asha.admin, DOT).await;
    logo.assert_ok()
        .assert_json_path("data.legal_name", "Asha Healthcare Private Limited");
    let id = logo.json()["data"]["logo_id"].as_i64().unwrap();
    let path = format!("/api/v1/company/logos/{id}");

    app.get("/api/v1/me")
        .acting_as(&cashier)
        .await
        .assert_json_path("context.logo_id", id);
    app.get(&path)
        .acting_as(&cashier)
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get(&path).acting_as(&birch.admin).await.assert_not_found();
    app.get(&path).await.assert_unauthorized();

    // An old invoice still finds the logo it was printed with, and the same picture again is that one...
    app.delete("/api/v1/company/logo")
        .acting_as(&asha.admin)
        .await
        .assert_ok()
        .assert_json_path("data.logo_id", json!(null))
        .assert_json_path("data.pan", "ABCDE1234F");
    app.get(&path).acting_as(&cashier).await.assert_ok();
    upload(&asha.admin, DOT).await.assert_json_path("data.logo_id", id);

    Ok(())
}
