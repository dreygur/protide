//! Data driven testing: run a single request once per CSV row.

use async_channel::Sender;
use http_parser::Request;
use std::collections::HashMap;

use super::{RunError, RunSettings, build_execution_request, report};
use crate::execution::{self, ExecutionError, ExecutionResult};

/// Progress event for data driven runs.
#[derive(Debug, Clone)]
pub enum DataDrivenProgress {
    /// A row is about to run; `row` counts from 0.
    Starting { row: usize, total: usize },
    /// A row finished.
    Completed {
        row: usize,
        result: DataDrivenResult,
    },
    /// The run ended; always the last event.
    Done,
}

/// Result for one CSV row.
#[derive(Debug, Clone)]
pub struct DataDrivenResult {
    /// Row number counted from 0, starting at the first data row after the
    /// header.
    pub row: usize,
    /// The row's variables, each CSV header with its cell.
    pub env_snapshot: HashMap<String, String>,
    /// The row's response, or why it has none.
    pub result: Result<ExecutionResult, RunError>,
}

/// Run `request` with `env` on a thread of its own, so a panic stays
/// contained to the row.
fn run_row(
    request: &Request,
    env: &HashMap<String, String>,
    settings: &RunSettings,
) -> Result<ExecutionResult, RunError> {
    let exec_req = build_execution_request(request, env, settings)?;
    let result = std::thread::spawn(move || execution::execute(exec_req, &Default::default()))
        .join()
        .unwrap_or(Err(ExecutionError::Panicked))?;
    Ok(result)
}

/// Parse CSV: the first row names the columns, every later row is data,
/// returned as a map from column name to cell.
fn parse_csv(content: &str) -> Result<Vec<HashMap<String, String>>, RunError> {
    let mut reader = csv::Reader::from_reader(content.as_bytes());

    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| RunError::Csv(format!("CSV header error: {}", e)))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();

    if headers.is_empty() {
        return Err(RunError::Csv("CSV has no header row".to_string()));
    }

    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| RunError::Csv(format!("CSV row error: {}", e)))?;
        let row: HashMap<String, String> = headers
            .iter()
            .zip(record.iter())
            .map(|(k, v)| (k.clone(), v.trim().to_string()))
            .collect();
        rows.push(row);
    }

    Ok(rows)
}

/// Parse `csv_content` and run `request` once per data row with `settings`.
/// Blocking: call from a background thread. `Done` is always the last
/// event, even when the CSV is rejected; the rejection is the `Err`.
pub fn run_data_driven(
    request: &Request,
    csv_content: &str,
    base_env: HashMap<String, String>,
    settings: &RunSettings,
    tx: Sender<DataDrivenProgress>,
) -> Result<(), RunError> {
    let rows = match parse_csv(csv_content) {
        Ok(rows) => rows,
        Err(e) => {
            report(&tx, DataDrivenProgress::Done);
            return Err(e);
        }
    };
    let total = rows.len();

    for (row, row_env) in rows.into_iter().enumerate() {
        report(&tx, DataDrivenProgress::Starting { row, total });
        let mut env = base_env.clone();
        env.extend(row_env.clone());
        let result = run_row(request, &env, settings);
        let result = DataDrivenResult {
            row,
            env_snapshot: row_env,
            result,
        };
        report(&tx, DataDrivenProgress::Completed { row, result });
    }

    report(&tx, DataDrivenProgress::Done);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::mock_http_server::{MockHttpServer, json_response};

    #[test]
    fn test_parse_csv_basic() {
        let csv = "name,email,age\nAlice,alice@example.com,30\nBob,bob@example.com,25";
        let rows = parse_csv(csv).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["name"], "Alice");
        assert_eq!(rows[0]["email"], "alice@example.com");
        assert_eq!(rows[1]["name"], "Bob");
    }

    #[test]
    fn test_parse_csv_empty_body() {
        assert_eq!(parse_csv("name,value\n").unwrap().len(), 0);
        let err = parse_csv("").expect_err("no header row is an error");
        assert!(err.to_string().contains("header"), "{err}");
    }

    #[test]
    fn test_parse_csv_trims_whitespace() {
        let csv = " key , value \n hello , world ";
        let rows = parse_csv(csv).unwrap();
        assert_eq!(rows[0]["key"], "hello");
        assert_eq!(rows[0]["value"], "world");
    }

    /// REGRESSION: a CSV error returned before `Done`, so a listener waiting
    /// for the end never saw it.
    #[test]
    fn a_csv_error_still_ends_with_done() {
        let request = &http_parser::parse("GET http://127.0.0.1:1/\n").expect("parse")[0];
        let (tx, rx) = async_channel::unbounded();
        let result = run_data_driven(
            request,
            "a,b\n1,2,3\n",
            HashMap::new(),
            &RunSettings::default(),
            tx,
        );
        assert!(result.is_err());
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            matches!(events.last(), Some(DataDrivenProgress::Done)),
            "{events:?}"
        );
    }

    #[test]
    fn each_row_sends_the_request_with_its_values() {
        let server = MockHttpServer::spawn(vec![json_response("{}"), json_response("{}")]);
        let request = &http_parser::parse("GET {{base}}/u/{{name}}\n").expect("parse")[0];
        let base_env = HashMap::from([("base".to_string(), server.url(""))]);
        let (tx, rx) = async_channel::unbounded();
        run_data_driven(
            request,
            "name\nalice\nbob\n",
            base_env,
            &RunSettings::default(),
            tx,
        )
        .expect("run");
        let targets: Vec<String> = server.requests().into_iter().map(|r| r.target).collect();
        assert_eq!(targets, ["/u/alice", "/u/bob"]);
        let completed = std::iter::from_fn(|| rx.try_recv().ok())
            .filter(|e| matches!(e, DataDrivenProgress::Completed { result, .. } if result.result.is_ok()))
            .count();
        assert_eq!(completed, 2);
    }
}
