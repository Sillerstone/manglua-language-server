use ropey::Rope;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use tokio::sync::RwLock;
use tower_lsp_server::ls_types::{TextDocumentContentChangeEvent, Uri};
use tracing::info;

pub struct Document {
    pub content: Rope,
    version: i32,
}

pub struct Documents {
    documents: Arc<RwLock<HashMap<Uri, Document>>>,
}

impl Documents {
    pub async fn add(&self, uri: Uri, content: &str, version: i32) {
        let mut documents = self.documents.write().await;
        documents.insert(
            uri,
            Document {
                content: Rope::from_str(content),
                version,
            },
        );
    }

    pub async fn update_partially(
        &self,
        uri: &Uri,
        version: i32,
        changes: Vec<TextDocumentContentChangeEvent>,
    ) {
        let mut documents = self.documents.write().await;
        if let Some(document) = documents.get_mut(uri) {
            document.version = version;
            for change in changes {
                if let Some(range) = change.range {
                    let content = &mut document.content;

                    let start_line = content.line(range.start.line as usize);
                    let start_idx = content.line_to_char(range.start.line as usize)
                        + start_line.utf16_cu_to_char(range.start.character as usize);

                    let end_line = content.line(range.end.line as usize);
                    let end_idx = content.line_to_char(range.end.line as usize)
                        + end_line.utf16_cu_to_char(range.end.character as usize);

                    content.remove(start_idx..end_idx);
                    if !change.text.is_empty() {
                        content.insert(start_idx, change.text.as_str());
                    }
                }
            }
            info!("{}", document.content);
        }
    }

    pub async fn remove(&self, uri: &Uri) {
        let mut documents = self.documents.write().await;
        documents.remove(uri);
    }
}

impl Default for Documents {
    fn default() -> Self {
        Documents {
            documents: Arc::new(RwLock::new(HashMap::with_capacity(10))),
        }
    }
}

pub static DOCUMENTS: LazyLock<Documents> = LazyLock::new(|| Documents::default());
