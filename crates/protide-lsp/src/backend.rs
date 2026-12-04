use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tokio::sync::RwLock;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

use crate::code_actions::code_actions;
use crate::completion::complete;
use crate::diagnostics::compute_diagnostics;
use crate::formatting::format_document;
use crate::hover::hover_at;
use crate::inlay_hints::inlay_hints;
use crate::semantic_tokens::tokenize;
use crate::symbols::{
    depends_at, document_symbols, goto_definition_at, prepare_rename_at, rename_symbol,
};
use crate::workspace::{workspace_goto_depends, workspace_symbols};

/// Name the server reports to the editor.
const SERVER_NAME: &str = "protide-lsp";

/// Text of a document the editor has not opened. Only `file:` URIs name a
/// file; the path is decoded from the URI, not taken from its escaped form.
async fn read_uri(uri: &Url) -> Option<String> {
    let path = uri.to_file_path().ok()?;
    match tokio::fs::read_to_string(&path).await {
        Ok(text) => Some(text),
        Err(e) => {
            tracing::warn!("could not read {}: {e}", path.display());
            None
        }
    }
}

/// The language server: open documents and the workspace root.
pub(crate) struct HttpLsp {
    client: Client,
    /// Text of every document the editor has open, newer than the disk copy.
    docs: Arc<RwLock<HashMap<Url, String>>>,
    root_uri: OnceLock<Url>,
}

impl HttpLsp {
    /// A server with no open documents and no root until `initialize`.
    pub(crate) fn new(client: Client) -> Self {
        Self {
            client,
            docs: Arc::new(RwLock::new(HashMap::new())),
            root_uri: OnceLock::new(),
        }
    }

    /// The open document's text, else the file on disk.
    async fn get_content(&self, uri: &Url) -> Option<String> {
        if let Some(text) = self.docs.read().await.get(uri) {
            return Some(text.clone());
        }
        read_uri(uri).await
    }

    fn root_path(&self) -> Option<PathBuf> {
        self.root_uri.get()?.to_file_path().ok()
    }

    async fn publish_diags(&self, uri: Url, content: &str) {
        let root = self.root_path();
        let content = content.to_string();
        // A workspace scan reads files, so it runs off the async workers.
        let task =
            tokio::task::spawn_blocking(move || compute_diagnostics(&content, root.as_deref()));
        match task.await {
            Ok(diags) => self.client.publish_diagnostics(uri, diags, None).await,
            Err(e) => {
                let message = format!("diagnostics failed: {e}");
                self.client.log_message(MessageType::ERROR, message).await;
            }
        }
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for HttpLsp {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        if let Some(uri) = params.root_uri
            && self.root_uri.set(uri).is_err()
        {
            tracing::warn!("initialize arrived twice; keeping the first workspace root");
        }
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(vec![
                        "@".to_string(),
                        "#".to_string(),
                        "{".to_string(),
                    ]),
                    ..Default::default()
                }),
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: vec![
                                    SemanticTokenType::KEYWORD,
                                    SemanticTokenType::STRING,
                                    SemanticTokenType::PROPERTY,
                                    SemanticTokenType::PARAMETER,
                                    SemanticTokenType::COMMENT,
                                    SemanticTokenType::NUMBER,
                                ],
                                token_modifiers: vec![SemanticTokenModifier::READONLY],
                            },
                            full: Some(SemanticTokensFullOptions::Bool(true)),
                            ..Default::default()
                        },
                    ),
                ),
                document_symbol_provider: Some(OneOf::Left(true)),
                definition_provider: Some(OneOf::Left(true)),
                workspace_symbol_provider: Some(OneOf::Left(true)),
                rename_provider: Some(OneOf::Right(RenameOptions {
                    prepare_provider: Some(true),
                    work_done_progress_options: Default::default(),
                })),
                code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
                document_formatting_provider: Some(OneOf::Left(true)),
                inlay_hint_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: SERVER_NAME.to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(MessageType::INFO, format!("{SERVER_NAME} initialized"))
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let text = params.text_document.text;
        self.docs.write().await.insert(uri.clone(), text.clone());
        self.publish_diags(uri, &text).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        if let Some(change) = params.content_changes.into_iter().last() {
            let uri = params.text_document.uri;
            self.docs
                .write()
                .await
                .insert(uri.clone(), change.text.clone());
            self.publish_diags(uri, &change.text).await;
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = &params.text_document.uri;
        self.docs.write().await.remove(uri);
        self.client
            .publish_diagnostics(uri.clone(), vec![], None)
            .await;
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let pos = params.text_document_position_params.position;
        let uri = &params.text_document_position_params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(hover_at(&content, pos))
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let pos = params.text_document_position.position;
        let uri = &params.text_document_position.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(Some(CompletionResponse::Array(complete(&content, pos))))
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(Some(SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data: tokenize(&content),
        })))
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(document_symbols(&content))
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let pos = params.text_document_position_params.position;
        let uri = &params.text_document_position_params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };

        if let Some(result) = goto_definition_at(&content, uri, pos) {
            return Ok(Some(result));
        }

        // An `@depends` target missing from this file may live in another one.
        if let Some(line) = content.lines().nth(pos.line as usize)
            && let Some(dep) = depends_at(line, pos.character as usize)
            && let Some(root_path) = self.root_path()
        {
            return Ok(workspace_goto_depends(&root_path, dep));
        }

        Ok(None)
    }

    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        let Some(root_path) = self.root_path() else {
            return Ok(None);
        };
        let symbols = workspace_symbols(&root_path, &params.query);
        Ok(if symbols.is_empty() {
            None
        } else {
            Some(symbols)
        })
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(prepare_rename_at(&content, params.position))
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let pos = params.text_document_position.position;
        let uri = &params.text_document_position.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        Ok(rename_symbol(&content, uri, pos, &params.new_name))
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        let actions = code_actions(&content, uri, params.range);
        Ok(if actions.is_empty() {
            None
        } else {
            Some(actions)
        })
    }

    async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        let edits = format_document(&content);
        Ok(if edits.is_empty() { None } else { Some(edits) })
    }

    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        let uri = &params.text_document.uri;
        let content = match self.get_content(uri).await {
            Some(c) => c,
            None => return Ok(None),
        };
        let hints = inlay_hints(&content, params.range);
        Ok(if hints.is_empty() { None } else { Some(hints) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    /// FIXED: the fallback read the URI's escaped path, so a file under a
    /// folder with a space in its name could not be read.
    #[tokio::test]
    async fn an_unopened_file_with_a_space_in_its_path_is_read() {
        let s = Scratch::new();
        s.write("My Docs/a.http", "GET https://x.com\n");
        let uri = Url::from_file_path(s.0.join("My Docs/a.http")).unwrap();
        assert_eq!(read_uri(&uri).await.as_deref(), Some("GET https://x.com\n"));
        let untitled = Url::parse("untitled:Untitled-1").unwrap();
        assert!(read_uri(&untitled).await.is_none());
    }
}
