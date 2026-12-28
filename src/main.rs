//! Framework-neutral bootstrap only. No HTTP server or business services yet.
mod modules;

fn main() {
    println!("Pharmacy ERP skeleton: complete Phase 0 framework validation before implementation.");
    println!("Planned domains: {}", modules::DOMAIN_NAMES.len());
}
