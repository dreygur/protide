mod backend;
mod code_actions;
mod completion;
mod diagnostics;
mod formatting;
mod hover;
mod inlay_hints;
mod semantic_tokens;
mod symbols;
#[cfg(test)]
mod test_support;
mod workspace;

use backend::HttpLsp;
use tower_lsp::{LspService, Server};

#[tokio::main]
async fn main() {
    // stdout carries the protocol, so logs go to stderr.
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();
    let (service, socket) = LspService::new(HttpLsp::new);
    Server::new(stdin, stdout, socket).serve(service).await;
}
