use app::modules::users::User;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::world::{World, medicine};

#[laravel::test]
async fn a_medicine_keeps_its_units_salts_and_unique_codes(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let id = world.medicine(&app, "PARA").await;
    let send = async |body: Value| app.post("/api/v1/medicines").acting_as(&world.manager).json(body).await;

    send(medicine("PARA"))
        .await
        .assert_unprocessable()
        .assert_json_path("field_errors.sku.0", "A medicine with this SKU already exists.");
    let mut same_barcode = medicine("OTHER");
    same_barcode["units"][1]["barcode"] = json!("890PARA");
    let mut no_base = medicine("OTHER");
    no_base["units"][0]["quantity"] = json!(5);
    for (body, field) in [(same_barcode, "units"), (no_base, "units")] {
        let refused = send(body).await;
        refused.assert_unprocessable();
        assert!(refused.json()["field_errors"][field].is_array());
    }
    let mut scheduled = medicine("SCHED");
    scheduled["classification"] = json!("schedule_h1");
    let refused = send(scheduled).await;
    refused.assert_unprocessable();
    assert!(refused.json()["field_errors"]["prescription_required"].is_array());

    for search in ["brand para", "890PARA", "paracet", "PARA"] {
        app.get(format!("/api/v1/medicines?search={}", search.replace(' ', "%20")))
            .acting_as(&world.cashier)
            .await
            .assert_ok()
            .assert_json_path("data.0.id", id)
            .assert_json_path("data.0.units.2.quantity", 100)
            .assert_json_path("data.0.composition.0.strength", "500 mg");
    }

    // Stock is counted in the base unit, so renaming it later would change every quantity...
    world.batch(&app, id, "B1", "12/2030").await;
    let mut renamed = medicine("PARA");
    renamed["units"][0]["name"] = json!("capsule");
    app.put(format!("/api/v1/medicines/{id}"))
        .acting_as(&world.manager)
        .json(renamed)
        .await
        .assert_unprocessable();
    let mut discontinued = medicine("PARA");
    discontinued["status"] = json!("discontinued");
    app.put(format!("/api/v1/medicines/{id}"))
        .acting_as(&world.manager)
        .json(discontinued)
        .await
        .assert_ok()
        .assert_json_path("data.status", "discontinued");

    app.post("/api/v1/medicines")
        .acting_as(&world.cashier)
        .json(medicine("NO"))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn a_batch_number_means_one_expiry_and_mrp(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let id = world.batch(&app, medicine_id, "b1", "02/2028").await;
    app.assert_database_has(
        "medicine_batches",
        json!({ "id": id, "batch_no": "B1", "expires_on": "2028-02-29" }),
    )
    .await;
    assert_eq!(world.batch(&app, medicine_id, "B1", "29/02/2028").await, id);

    for wrong in [
        json!({ "batch_no": "B1", "expiry": "03/2028", "mrp": "50", "price_quantity": 10 }),
        json!({ "batch_no": "B1", "expiry": "02/2028", "mrp": "51", "price_quantity": 10 }),
        json!({ "batch_no": "B2", "expiry": "sometime", "mrp": "50", "price_quantity": 10 }),
        json!({ "batch_no": "B2", "expiry": "02/2028", "mrp": "50", "price": "50.01", "price_quantity": 10 }),
    ] {
        app.post(format!("/api/v1/medicines/{medicine_id}/batches"))
            .acting_as(&world.keeper)
            .json(json!({ "batch": wrong }))
            .await
            .assert_unprocessable();
    }

    Ok(())
}

const TEMPLATE: &str = include_str!("../../frontend/public/medicine-import-template.csv");

async fn upload(app: &Application, user: &User, path: &str, key: &str, file: impl Into<Vec<u8>>) -> TestResponse {
    app.post(format!("/api/v1/medicines/{path}"))
        .acting_as(user)
        .header("idempotency-key", format!("test-key-{key}"))
        .attach("file", Attachment::from_data(file.into(), "medicines.csv"))
        .await
}

async fn count(world: &World) -> laravel::Result<i64> {
    let tenant_id = world.tenant_id();
    let count = db::query!("SELECT COUNT(*) FROM medicines WHERE tenant_id = {tenant_id}")
        .scalar::<i64>()
        .await?;

    Ok(count.unwrap())
}

#[laravel::test]
async fn an_import_adds_every_medicine_once(app: Application) -> laravel::Result<()> {
    let (asha, birch) = (World::new("asha").await?, World::new("birch").await?);
    // Another tenant's codes are no obstacle...
    upload(&app, &birch.manager, "imports", "birch", TEMPLATE)
        .await
        .assert_created();

    upload(&app, &asha.manager, "import-preview", "unused", TEMPLATE)
        .await
        .assert_ok()
        .assert_json_path("data.problem_count", 0)
        .assert_json_path("data.count", 2)
        .assert_json_path("data.unclassified", 2);
    assert_eq!(count(&asha).await?, 0);

    for _ in 0..2 {
        upload(&app, &asha.manager, "imports", "once", TEMPLATE)
            .await
            .assert_created()
            .assert_json_path("data.count", 2);
    }
    assert_eq!(count(&asha).await?, 2);
    app.get("/api/v1/medicines?search=EXAMPLE0001")
        .acting_as(&asha.manager)
        .await
        .assert_json_path("data.0.sku", "EXAMPLE-1")
        .assert_json_path("data.0.classification", "unclassified")
        .assert_json_path("data.0.units.2.quantity", 100)
        .assert_json_path("data.0.composition.1.strength", "65 mg");
    let tenant_id = asha.tenant_id();
    let audited = db::query!(
        "SELECT COUNT(*) FROM audit_events WHERE tenant_id = {tenant_id}
         AND action IN ('medicine.created', 'medicine.imported')"
    )
    .scalar::<i64>()
    .await?;
    assert_eq!(audited, Some(3));

    // The same file as a new command adds nothing, because the medicines are there...
    upload(&app, &asha.manager, "imports", "again", TEMPLATE)
        .await
        .assert_unprocessable();
    for path in ["import-preview", "imports"] {
        upload(&app, &asha.cashier, path, "cashier", TEMPLATE)
            .await
            .assert_forbidden();
    }

    Ok(())
}

#[laravel::test]
async fn one_wrong_line_stops_the_whole_import(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.medicine(&app, "PARA").await;
    let file = "\u{feff}SKU,Name,Form,Classification,GST rate,HSN code,Base unit,Pack 1,Pack 1 quantity,Pack 1 barcode\r\n\
        GOOD,Good,tablet,over_the_counter,12,3004,tablet,strip,10,1\r\n\
        para,Taken,tablet,,,,tablet,strip,10,890para\r\n\
        A,\"Two\nlines\",tablet,schedule_h1,12%,30,tablet,strip,ten,2\r\n\
        a,Again,,schedule_z,200,,tablet,Tablet,1,2\r\n\
        B,Excel,tablet,,,,tablet,strip,10,8.90123E+12\r\n\
        ,,,,,,,,,\r\n";
    let preview = upload(&app, &world.manager, "import-preview", "unused", file).await;
    preview.assert_ok().assert_json_path("data.count", 5);
    let found: Vec<_> = preview.json()["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            (
                problem["line"].as_u64().unwrap(),
                problem["column"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    for expected in [
        (3, "sku"),
        (3, "barcode"),
        (4, "gst_rate"),
        (4, "hsn_code"),
        (4, "pack_1_quantity"),
        (4, "prescription_required"),
        // The name on line 4 takes two lines...
        (6, "sku"),
        (6, "barcode"),
        (6, "form"),
        (6, "classification"),
        (6, "gst_rate"),
        (6, "packs"),
        (7, "pack_1_barcode"),
    ] {
        assert!(
            found.contains(&(expected.0, expected.1.to_owned())),
            "{expected:?} is not in {found:?}"
        );
    }
    assert!(!found.iter().any(|(line, _)| *line == 2), "{found:?}");

    let refused = upload(&app, &world.manager, "imports", "wrong", file).await;
    refused.assert_unprocessable();
    // What MySQL sees as the same name, and the check doesn't, is refused by MySQL...
    let accents = "sku,name,form,base_unit\r\ncafe,One,tablet,tablet\r\ncafé,Two,tablet,tablet\r\n";
    let refused = upload(&app, &world.manager, "imports", "accents", accents).await;
    refused.assert_unprocessable();
    assert!(
        refused.json()["field_errors"]["file"][0]
            .as_str()
            .unwrap()
            .contains("Line 3")
    );
    assert_eq!(count(&world).await?, 1);

    for (file, reason) in [
        (&b"sku,name,form,base_unit\r\nA,B\xe9,tablet,tablet"[..], "UTF-8"),
        (b"sku,name,form,base_unit,colour\r\nA,B,tablet,tablet,red", "colour"),
        (b"sku,name,form\r\nA,B,tablet", "base_unit"),
        (b"sku,name,form,base_unit\r\nA,B", "Line 2"),
        (b"sku,name,form,base_unit\r\n", "no medicines"),
    ] {
        let refused = upload(&app, &world.manager, "import-preview", "unused", file).await;
        refused.assert_unprocessable();
        let said = refused.json()["field_errors"]["file"][0].as_str().unwrap().to_owned();
        assert!(said.contains(reason), "{said}");
    }

    Ok(())
}

#[laravel::test]
#[ignore = "measures the largest file"]
async fn the_largest_import_is_quick(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let mut file = "sku,name,form,manufacturer,base_unit,pack_1,pack_1_quantity,pack_1_barcode,salt_1,strength_1,salt_2,strength_2\n"
        .to_owned();
    for n in 0..2000 {
        file += &format!(
            "M{n},Medicine {n},tablet,Maker {},tablet,strip,10,89{n},Salt {},5 mg,Salt x{n},1 mg\n",
            n % 50,
            n % 300
        );
    }
    for path in ["import-preview", "imports"] {
        let started = std::time::Instant::now();
        assert!(
            upload(&app, &world.manager, path, "large", file.clone())
                .await
                .status()
                .is_success()
        );
        println!("{path}: {:?}", started.elapsed());
    }

    Ok(())
}
