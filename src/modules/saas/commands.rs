use laravel::console::{Console, command};
use laravel::model::update;
use serde_json::json;

use crate::modules::{audit, users};

/// Let someone run the service: create tenants, set plans and suspend tenants.
#[command("platform:admin")]
async fn platform_admin(
    email: String,
    /// The person's name, for a new account.
    #[arg(long, default_value = "Platform administrator")]
    name: String,
    /// Take the right away.
    #[arg(long)]
    revoke: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    laravel::db::transaction(async |_| {
        let (mut user, _) = users::find_or_create(&name, &email.trim().to_lowercase()).await?;
        update!(user {
            platform_admin: !revoke
        })
        .await?;
        audit::record(
            audit::Event::new("platform_admin.changed", None, None)
                .target("user", user.id)
                .details(json!({ "platform_admin": !revoke })),
        )
        .await
    })
    .await?;

    console.success(if revoke { "The right is taken away." } else { "Done." });
    if !revoke {
        console.info("They set a password with \"Forgot password\", and must turn on two-factor sign-in.");
    }

    Ok(())
}
