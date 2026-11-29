use crate::parser::PARSER;
use ropey::Rope;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use tokio::sync::RwLock;
use tower_lsp_server::ls_types::{TextDocumentContentChangeEvent, Uri};
use tree_sitter::{InputEdit, Point, Tree};

struct Document {
    content: Rope,
    tree: Tree,
    version: i32,
}

impl Document {
    async fn apply_changes(&mut self, changes: &[TextDocumentContentChangeEvent]) {
        for change in changes {
            let Some(range) = change.range else { continue };
            let content = &mut self.content;

            let start_line = content.line(range.start.line as usize);
            let start_idx = content.line_to_char(range.start.line as usize)
                + start_line.utf16_cu_to_char(range.start.character as usize);

            let end_line = content.line(range.end.line as usize);
            let end_idx = content.line_to_char(range.end.line as usize)
                + end_line.utf16_cu_to_char(range.end.character as usize);

            let old_end_byte = content.char_to_byte(end_idx);

            let content_length = content.len_chars();
            if start_idx == content_length {
                content.append(Rope::from_str(change.text.as_str()));
            } else {
                content.remove(start_idx..end_idx);
                if !change.text.is_empty() {
                    content.insert(start_idx, change.text.as_str());
                }
            }

            let start_idx_bytes = content.char_to_byte(start_idx);
            let new_end_position = Point::new(
                range.end.line as usize
                    + change
                        .text
                        .chars()
                        .into_iter()
                        .filter(|char| char.eq(&'\n'))
                        .count(),
                change.text.len(),
            );
            self.tree.edit(&InputEdit {
                start_byte: start_idx_bytes,
                old_end_byte,
                new_end_byte: start_idx_bytes + change.text.len(),
                start_position: Point::new(
                    range.start.line as usize,
                    range.start.character as usize,
                ),
                old_end_position: Point::new(range.end.line as usize, range.end.character as usize),
                new_end_position,
            });
        }

        self.tree = PARSER
            .lock()
            .await
            .parse(self.content.to_string().as_str(), Some(&self.tree))
            .await;
    }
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
                tree: PARSER.lock().await.parse(content, None).await,
                version,
            },
        );
    }

    pub async fn update_partially(
        &self,
        uri: &Uri,
        version: i32,
        changes: &[TextDocumentContentChangeEvent],
    ) {
        let mut documents = self.documents.write().await;
        if let Some(document) = documents.get_mut(uri) {
            document.version = version;
            document.apply_changes(changes).await;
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
