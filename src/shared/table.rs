//! CSV files that people fill in: reading them, and saying what is wrong on which line.
use std::collections::HashMap;
use std::fmt::Display;
use std::str::FromStr;

use laravel::http::UploadedFile;
use laravel::validation::{InvalidInput, Validate, ValidationError, invalid};
use serde::Serialize;

/// A preview shows this many problems and counts the rest.
pub const MOST_SHOWN: usize = 100;

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, extensions("csv"), max_kilobytes(2048))]
    pub file: UploadedFile,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The line in the file, where the header is line 1.
    pub line: u64,
    pub column: String,
    pub message: String,
}

/// What a kind of file may and must hold.
pub struct Table<'a> {
    /// What a line is, in the plural.
    pub of: &'a str,
    pub most_rows: usize,
    pub is_column: fn(&str) -> bool,
    pub required: &'a [&'a str],
}

/// Turns each line into a record with `row`, which reports what it can't read. A file that isn't such a table at all
/// is a 422.
pub fn read<T>(
    bytes: &[u8],
    table: &Table,
    mut row: impl FnMut(&mut Cells) -> T,
) -> laravel::Result<(Vec<T>, Vec<Problem>)> {
    let Ok(text) = str::from_utf8(bytes) else {
        invalid!(file => "The file isn't UTF-8. In Excel, save it as \"CSV UTF-8\".");
    };
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let mut columns = HashMap::new();
    for (index, name) in reader.headers()?.iter().enumerate() {
        let name = name.to_lowercase().replace(' ', "_");
        if !(table.is_column)(&name) {
            invalid!(file => format!("There is no column \"{name}\". Use the names in the template."));
        }
        if columns.insert(name.clone(), index).is_some() {
            invalid!(file => format!("The column \"{name}\" is there twice."));
        }
    }
    for name in table.required {
        if !columns.contains_key(*name) {
            invalid!(file => format!("The column \"{name}\" is missing."));
        }
    }

    let (mut rows, mut problems) = (Vec::new(), Vec::new());
    let mut lines = Lines { text, byte: 0, line: 1 };
    for record in reader.records() {
        let record = match record {
            Ok(record) => record,
            Err(error) => {
                let line = lines.at(error.position());
                invalid!(file => format!("Line {line} doesn't have as many cells as the first line."));
            }
        };
        // Excel leaves empty lines at the end...
        if record.iter().all(str::is_empty) {
            continue;
        }
        if rows.len() == table.most_rows {
            invalid!(file => format!("A file can hold {} {}. Split it.", table.most_rows, table.of));
        }
        let mut cells = Cells {
            line: lines.at(record.position()),
            record: &record,
            columns: &columns,
            problems: &mut problems,
        };
        rows.push(row(&mut cells));
    }
    if rows.is_empty() {
        invalid!(file => format!("The file holds no {}.", table.of));
    }

    Ok((rows, problems))
}

/// Counts lines as a spreadsheet does. The reader's own count is one short after Windows line ends.
struct Lines<'a> {
    text: &'a str,
    byte: usize,
    line: u64,
}

impl Lines<'_> {
    /// The line where the record at `position` starts. Ask in the order of the file.
    fn at(&mut self, position: Option<&csv::Position>) -> u64 {
        let bytes = self.text.as_bytes();
        let mut end = position.map_or(self.byte, |position| position.byte() as usize);
        // A record's position can be the line end before it...
        while matches!(bytes.get(end), Some(b'\r' | b'\n')) {
            end += 1;
        }
        self.line += bytes[self.byte..end].iter().filter(|byte| **byte == b'\n').count() as u64;
        self.byte = end;

        self.line
    }
}

/// One line of the file, by column.
pub struct Cells<'a> {
    pub line: u64,
    record: &'a csv::StringRecord,
    columns: &'a HashMap<String, usize>,
    problems: &'a mut Vec<Problem>,
}

impl Cells<'_> {
    pub fn problem(&mut self, column: &str, message: impl Display) {
        self.problems.push(Problem {
            line: self.line,
            column: column.to_owned(),
            message: message.to_string(),
        });
    }

    pub fn text(&self, column: &str) -> String {
        let cell = self.columns.get(column).and_then(|index| self.record.get(*index));

        cell.unwrap_or_default().to_owned()
    }

    pub fn optional(&self, column: &str) -> Option<String> {
        Some(self.text(column)).filter(|text| !text.is_empty())
    }

    /// A SKU or barcode. Excel shows a long number as 8.90123E+12 and saves it like that, which loses digits.
    pub fn code(&mut self, column: &str) -> Option<String> {
        let code = self.optional(column)?;
        if code.to_uppercase().contains("E+") && f64::from_str(&code).is_ok() {
            self.problem(
                column,
                "Excel has shortened this number. Format the column as text and enter it again.",
            );
        }

        Some(code)
    }

    pub fn number<T: FromStr>(&mut self, column: &str, message: &str) -> Option<T> {
        let number = self.optional(column)?.parse().ok();
        if number.is_none() {
            self.problem(column, message);
        }

        number
    }

    pub fn yes(&mut self, column: &str) -> bool {
        match self.text(column).to_lowercase().as_str() {
            "yes" | "y" | "true" | "1" => true,
            "" | "no" | "n" | "false" | "0" => false,
            _ => {
                self.problem(column, "Enter yes or no.");
                false
            }
        }
    }
}

/// What a refusal says, by field. Any other error stays an error.
pub fn refusals(error: laravel::Error) -> laravel::Result<Vec<(String, String)>> {
    match error.downcast_ref::<InvalidInput>() {
        Some(invalid) => Ok(messages(invalid)),
        None => Err(error),
    }
}

/// What the form for one record would refuse, by field.
pub async fn broken_rules(record: &(impl Validate + Sync)) -> laravel::Result<Vec<(String, String)>> {
    match record.validate().await {
        Ok(()) => Ok(Vec::new()),
        Err(ValidationError::Invalid(invalid)) => Ok(messages(&invalid)),
        Err(ValidationError::Failed(error)) => Err(error),
    }
}

fn messages(invalid: &InvalidInput) -> Vec<(String, String)> {
    invalid
        .errors()
        .iter()
        .flat_map(|(field, messages)| {
            messages
                .iter()
                .map(|message| (field.to_string(), message.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}
