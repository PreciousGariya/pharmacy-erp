mod check;

use laravel::schedule::{self, Schedule};

use crate::modules::reports::exports;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(exports::prune).hourly();
}
