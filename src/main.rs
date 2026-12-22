//! `creed-lsp` speaks the Language Server Protocol over stdin and stdout

use std::{error::Error, sync::LazyLock};

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    notification::{Notification as _, *},
    request::{Request as _, *},
    *,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{data::Library, server::Server};

mod complete;
mod data;
mod document;
mod names;
mod reference;
mod server;
mod settings;
#[cfg(test)]
mod tests;
mod text;
mod workspace;

type AnyError = Box<dyn Error + Send + Sync>;

static LIBRARY: LazyLock<Library> = LazyLock::new(Library::load);

fn main() -> Result<(), AnyError> {
    if let Some(argument) = std::env::args().nth(1) {
        return match argument.as_str() {
            "--version" | "-V" => {
                println!(
                    "creed-lsp {} (symbolics.dev {})",
                    env!("CARGO_PKG_VERSION"),
                    LIBRARY.version
                );
                Ok(())
            }
            _ => Err("creed-lsp is a language server: an editor runs it, without arguments".into()),
        };
    }
    let (connection, threads) = Connection::stdio();
    run(&connection)?;
    drop(connection);
    threads.join()?;
    Ok(())
}

fn notify<N: notification::Notification>(
    connection: &Connection,
    params: N::Params,
) -> Result<(), AnyError>
where
    N::Params: Serialize,
{
    let notification = Notification::new(N::METHOD.into(), params);
    connection.sender.send(notification.into())?;
    Ok(())
}

fn warn(connection: &Connection, message: String) -> Result<(), AnyError> {
    let typ = MessageType::WARNING;
    notify::<ShowMessage>(connection, ShowMessageParams { typ, message })
}

fn publish(connection: &Connection, server: &Server, uri: Uri) -> Result<(), AnyError> {
    let diagnostics = server.diagnostics(&uri);
    notify::<PublishDiagnostics>(
        connection,
        PublishDiagnosticsParams::new(uri, diagnostics, None),
    )
}

fn run(connection: &Connection) -> Result<(), AnyError> {
    let (id, init) = connection.initialize_start()?;
    let init: InitializeParams = serde_json::from_value(init)?;
    // Editors that ask for diagnostics aren't sent them too
    let document = init.capabilities.text_document.as_ref();
    let pull = document.is_some_and(|t| t.diagnostic.is_some());
    let workspace = init.capabilities.workspace.as_ref();
    let refresh = (workspace.and_then(|w| w.diagnostic.as_ref()))
        .is_some_and(|d| d.refresh_support == Some(true));
    let info = json!({ "name": "creed-lsp", "version": env!("CARGO_PKG_VERSION") });
    let capabilities = Server::capabilities(pull);
    connection.initialize_finish(
        id,
        json!({ "capabilities": capabilities, "serverInfo": info }),
    )?;

    #[allow(deprecated)] // For editors without workspace folders
    let roots = match init.workspace_folders {
        Some(folders) => folders.into_iter().map(|f| f.uri).collect(),
        None => Vec::from_iter(init.root_uri),
    };
    let roots = roots.iter().filter_map(workspace::uri_to_path).collect();
    let mut server = Server::new(&LIBRARY, roots);
    if let Err(message) = server.configure(init.initialization_options.unwrap_or_default()) {
        warn(connection, message)?;
    }

    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    return Ok(());
                }
                handle(connection, &server, request)?;
            }
            Message::Notification(notification) => {
                let params = notification.params;
                let changed = match notification.method.as_str() {
                    DidOpenTextDocument::METHOD => {
                        let params: DidOpenTextDocumentParams = serde_json::from_value(params)?;
                        let document = params.text_document;
                        server.open(document.uri.clone(), document.text);
                        vec![document.uri]
                    }
                    DidChangeTextDocument::METHOD => {
                        let mut params: DidChangeTextDocumentParams =
                            serde_json::from_value(params)?;
                        let uri = params.text_document.uri;
                        if let Some(change) = params.content_changes.pop() {
                            server.open(uri.clone(), change.text);
                        }
                        vec![uri]
                    }
                    DidCloseTextDocument::METHOD => {
                        let params: DidCloseTextDocumentParams = serde_json::from_value(params)?;
                        server.close(&params.text_document.uri);
                        vec![params.text_document.uri]
                    }
                    DidChangeConfiguration::METHOD => {
                        let params: DidChangeConfigurationParams = serde_json::from_value(params)?;
                        if let Err(message) = server.configure(params.settings) {
                            warn(connection, message)?;
                        }
                        if pull && refresh {
                            let method = WorkspaceDiagnosticRefresh::METHOD.into();
                            let id = String::from("creed-refresh").into();
                            connection
                                .sender
                                .send(Request::new(id, method, Value::Null).into())?;
                        }
                        server.open_documents()
                    }
                    _ => vec![],
                };
                if !pull {
                    for uri in changed {
                        publish(connection, &server, uri)?;
                    }
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

/// Answers a request. Go to references reads the workspace's files, so it's answered from
/// another thread, and completion and hover don't wait for it
fn handle(connection: &Connection, server: &Server, request: Request) -> Result<(), AnyError> {
    let id = request.id.clone();
    let answer = if request.method == References::METHOD {
        match params(request).map(|p| server.references(p)) {
            Ok(Some(search)) => {
                let sender = connection.sender.clone();
                std::thread::spawn(move || {
                    // The editor may be gone by now
                    let _ = sender.send(Response::new_ok(id, search.run()).into());
                });
                return Ok(());
            }
            Ok(None) => Ok(Value::Null),
            Err(err) => Err(err),
        }
    } else {
        respond(server, request)
    };
    let response = match answer {
        Ok(value) => Response::new_ok(id, value),
        Err((code, message)) => Response::new_err(id, code as i32, message),
    };
    connection.sender.send(response.into())?;
    Ok(())
}

type Failure = (ErrorCode, String);

fn params<P: DeserializeOwned>(request: Request) -> Result<P, Failure> {
    serde_json::from_value(request.params)
        .map_err(|err| (ErrorCode::InvalidParams, err.to_string()))
}

fn respond(server: &Server, request: Request) -> Result<Value, Failure> {
    /// Answers with a method of the server, given the request's parameters
    fn with<P: DeserializeOwned, R: Serialize>(
        request: Request,
        answer: impl FnOnce(P) -> R,
    ) -> Result<Value, Failure> {
        let answer = answer(params(request)?);
        serde_json::to_value(answer).map_err(|err| (ErrorCode::InternalError, err.to_string()))
    }
    match request.method.as_str() {
        Completion::METHOD => with(request, |p| server.completion(p)),
        ResolveCompletionItem::METHOD => with(request, |p| server.resolve(p)),
        HoverRequest::METHOD => with(request, |p| server.hover(p)),
        GotoDefinition::METHOD | GotoDeclaration::METHOD => with(request, |p| server.definition(p)),
        DocumentSymbolRequest::METHOD => with(request, |p: DocumentSymbolParams| {
            server.symbols(&p.text_document.uri)
        }),
        DocumentLinkRequest::METHOD => with(request, |p: DocumentLinkParams| {
            server.links(&p.text_document.uri)
        }),
        InlayHintRequest::METHOD => with(request, |p| server.inlay_hints(p)),
        CodeActionRequest::METHOD => with(request, |p| server.code_actions(p)),
        DocumentDiagnosticRequest::METHOD => with(
            request,
            |p: DocumentDiagnosticParams| json!({ "kind": "full", "items": server.diagnostics(&p.text_document.uri) }),
        ),
        server::DOCUMENT_REQUEST => with(request, |p: server::DocumentParams| {
            server.whole_document(&p.uri)
        }),
        server::WORKS_REQUEST => Ok(json!(server.works())),
        server::LOCATE_REQUEST => with(request, |p: server::TextParams| server.locate(&p.text)),
        server::COMPLETE_REQUEST => with(request, |p: server::TextParams| {
            server.complete_text(&p.text)
        }),
        server::SEARCH_REQUEST => with(request, |p: server::TextParams| server.search(&p.text)),
        method => Err((
            ErrorCode::MethodNotFound,
            format!("unknown request: {method}"),
        )),
    }
}
