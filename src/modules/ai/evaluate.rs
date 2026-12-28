use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{documents, provider, questions};
use crate::modules::reports::Report;

#[derive(Deserialize)]
struct Cases {
    today: Date,
    invoices: Vec<Document>,
    prescriptions: Vec<Document>,
    questions: Vec<Question>,
}

#[derive(Deserialize)]
struct Document {
    file: String,
    expected: Value,
}

#[derive(Deserialize)]
struct Question {
    question: String,
    expected: Value,
}

/// Every value in the expected answer that the real one has in the same place, and how many there are. What the model
/// adds counts against it too.
fn score(expected: &Value, actual: &Value) -> (usize, usize) {
    match (expected, actual) {
        (Value::Object(fields), _) => {
            let extra = actual.as_object().map_or(0, |actual| {
                actual
                    .iter()
                    .filter(|(key, value)| !fields.contains_key(*key) && !value.is_null())
                    .count()
            });
            fields
                .iter()
                .map(|(key, value)| score(value, &actual[key]))
                .fold((0, extra), |sum, part| (sum.0 + part.0, sum.1 + part.1))
        }
        (Value::Array(items), _) => {
            let actual = actual.as_array().map_or(&[][..], Vec::as_slice);
            (0..items.len().max(actual.len()))
                .map(|index| match (items.get(index), actual.get(index)) {
                    (Some(item), found) => score(item, found.unwrap_or(&Value::Null)),
                    _ => (0, 1),
                })
                .fold((0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1))
        }
        _ => (usize::from(same(expected, actual)), 1),
    }
}

fn same(expected: &Value, actual: &Value) -> bool {
    let (Some(expected), Some(actual)) = (expected.as_str(), actual.as_str()) else {
        return expected == actual;
    };
    match (expected.parse::<Decimal>(), actual.parse::<Decimal>()) {
        (Ok(expected), Ok(actual)) => expected == actual,
        _ => {
            let words = |text: &str| text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
            words(expected) == words(actual)
        }
    }
}

/// Measure the assistant on synthetic documents. It asks the real provider, which costs money.
#[command("ai:evaluate")]
async fn evaluate(
    /// The directory with `cases.json` and its documents.
    #[arg(long, default_value = "tests/fixtures/assistant")]
    cases: PathBuf,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(provider) = provider() else {
        laravel::abort!(500, "Set AI_PROVIDER first.");
    };
    let read: Cases = serde_json::from_slice(&std::fs::read(cases.join("cases.json"))?)?;
    let mut totals = Vec::new();

    for (job, documents) in [("invoices", &read.invoices), ("prescriptions", &read.prescriptions)] {
        let mut total = (0, 0);
        for document in documents {
            let bytes = std::fs::read(cases.join(&document.file))?;
            let content_type = match document.file.rsplit('.').next() {
                Some("pdf") => "application/pdf",
                _ => "image/png",
            };
            let actual = if job == "invoices" {
                documents::read_invoice(bytes, content_type)
                    .await
                    .map(|read| json!(read))
            } else {
                documents::read_prescription(bytes, content_type)
                    .await
                    .map(|read| json!(read))
            };
            let part = score(&document.expected, &actual.unwrap_or(Value::Null));
            console.line(format!("{}: {} of {}", document.file, part.0, part.1));
            total = (total.0 + part.0, total.1 + part.1);
        }
        totals.push((job, total));
    }

    let mut total = (0, 0);
    for case in &read.questions {
        let actual = questions::find(&case.question, read.today, Report::VARIANTS).await;
        let part = score(&case.expected, &actual.map_or(Value::Null, |choice| json!(choice)));
        console.line(format!("\"{}\": {} of {}", case.question, part.0, part.1));
        total = (total.0 + part.0, total.1 + part.1);
    }
    totals.push(("questions", total));

    console.info(format!("Provider: {provider}"));
    for (job, (right, all)) in totals {
        let percent = Decimal::from(right as i64 * 100) / Decimal::from(all.max(1) as i64);
        console.info(format!("{job}: {right} of {all} fields right, {}%", percent.round(1)));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_missing_and_invented_fields_all_count() {
        let expected = json!({ "no": "S-1", "total": "10.50", "lines": [{ "name": "Dolo 650", "quantity": 2 }] });
        for (actual, right) in [
            (expected.clone(), (4, 4)),
            (
                json!({ "no": "s-1", "total": "10.5", "lines": [{ "name": "DOLO  650", "quantity": 2 }] }),
                (4, 4),
            ),
            (
                json!({ "no": "S-1", "total": "10.05", "lines": [{ "name": "Dolo 650", "quantity": 3 }] }),
                (2, 4),
            ),
            (
                json!({ "no": "S-1", "date": "2026-01-01", "total": null, "lines": [] }),
                (1, 5),
            ),
            (
                json!({ "no": "S-1", "total": "10.50", "lines": [{ "name": "Dolo 650", "quantity": 2 }, {}] }),
                (4, 5),
            ),
            (Value::Null, (0, 4)),
        ] {
            assert_eq!(score(&expected, &actual), right, "{actual}");
        }
    }
}
