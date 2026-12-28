use app::config::database::connection;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_api_reports_its_version(app: Application) {
    app.get("/api/v1/version")
        .await
        .assert_ok()
        .assert_json(json!({ "version": env!("CARGO_PKG_VERSION") }));
}

#[laravel::test]
async fn the_health_route_answers(app: Application) {
    app.get("/up").await.assert_ok();
}

#[laravel::test]
async fn it_is_ready_when_the_database_answers(app: Application) {
    app.get("/api/v1/ready").await.assert_no_content();
}

#[laravel::test(app = without_database)]
async fn it_is_not_ready_without_a_database(app: Application) {
    app.get("/up").await.assert_ok();
    app.get("/api/v1/ready").await.assert_status(503);
}

fn without_database() -> Application {
    app::testing::configure()
        .with_config(|config, _| {
            config
                .database
                .add_connection("mysql", connection("mysql://nobody@127.0.0.1:9/nothing"));
        })
        .create()
}
