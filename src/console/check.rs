use laravel::auth::TwoFactorCredentials;
use laravel::console::{Console, command};
use laravel::crypt::Encrypted;
use laravel::db;
use laravel::time::Timestamp;

use crate::modules::inventory;
use crate::shared::{files, signature};

/// Of one kind and tenant, because one cause can break every batch.
const MOST_SHOWN: usize = 20;

/// Check that stock, books, scans and the key fit together. Changes nothing.
#[command("data:check")]
async fn check(console: &mut Console) -> laravel::Result<()> {
    let mut problems = 0;

    // Fails when the migrations never ran here, so an empty database can't pass...
    let tenants = db::query!("SELECT id, slug FROM tenants ORDER BY id")
        .select_as::<(i64, String)>()
        .await?;
    for (tenant_id, slug) in &tenants {
        let wrong = inventory::reconcile(*tenant_id).await?;
        problems += wrong.len();
        for wrong in wrong.iter().take(MOST_SHOWN) {
            console.error(format!("{slug}: stock doesn't add up: {wrong:?}"));
        }
    }

    // Without a join, which takes hours when a fresh restore has no table statistics yet...
    let unbalanced = db::query!(
        "SELECT tenant_id, journal_entry_id FROM journal_lines
         GROUP BY tenant_id, journal_entry_id HAVING SUM(debit) = 0 OR SUM(debit) <> SUM(credit)
         UNION ALL
         SELECT tenant_id, id FROM journal_entries WHERE id NOT IN (SELECT journal_entry_id FROM journal_lines)"
    )
    .select_as::<(i64, i64)>()
    .await?;
    problems += unbalanced.len();
    for (tenant_id, id) in unbalanced.iter().take(MOST_SHOWN) {
        console.error(format!("Tenant {tenant_id}: journal entry {id} doesn't balance."));
    }

    let scans = db::query!(
        "SELECT 'Scan', id, path, sha256 FROM prescription_scans
         UNION ALL SELECT 'Logo', id, path, sha256 FROM company_logos"
    )
    .select_as::<(String, i64, String, String)>()
    .await?;
    for (kind, id, path, sha256) in &scans {
        let problem = match files::get(path).await {
            Ok(bytes) if signature::sha256(&bytes) == *sha256 => continue,
            Ok(_) => "is not the file that was stored",
            Err(_) => "is missing or can't be decrypted with this APP_KEY",
        };
        problems += 1;
        console.error(format!("{kind} {id} {problem}."));
    }

    let secrets = db::query!("SELECT two_factor FROM users WHERE two_factor IS NOT NULL")
        .select_as::<Encrypted<TwoFactorCredentials>>()
        .await;
    if secrets.is_err() {
        problems += 1;
        console.error("Two-factor secrets can't be decrypted with this APP_KEY.");
    }

    let last = db::query!("SELECT MAX(created_at) FROM audit_events")
        .scalar::<Option<Timestamp>>()
        .await?
        .flatten();
    console.info(format!(
        "{} tenants, {} scans and logos. The last recorded action: {}.",
        tenants.len(),
        scans.len(),
        last.map_or("none".into(), |at| at.to_string()),
    ));
    if problems > 0 {
        laravel::abort!(500, "{problems} problems found.");
    }
    console.success("Stock, books, scans and the key fit together.");

    Ok(())
}
