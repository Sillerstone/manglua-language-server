use crate::parser::PARSER;
use ropey::Rope;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use tokio::sync::RwLock;
use tower_lsp_server::ls_types::{TextDocumentContentChangeEvent, Uri};
use tree_sitter::{InputEdit, Node, Point, Tree};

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

            let start_line_idx = range.start.line as usize;
            let start_line = content.line(start_line_idx);
            let start_idx = content.line_to_char(start_line_idx)
                + start_line.utf16_cu_to_char(range.start.character as usize);

            let end_line_idx = range.end.line as usize;
            let end_line = content.line(end_line_idx);
            let end_idx = content.line_to_char(end_line_idx)
                + end_line.utf16_cu_to_char(range.end.character as usize);

            let start_byte = content.char_to_byte(start_idx);
            let old_end_byte = content.char_to_byte(end_idx);

            let start_line_byte = content.line_to_byte(start_line_idx);
            let end_line_byte = content.line_to_byte(end_line_idx);
            let start_position = Point::new(start_line_idx, start_byte - start_line_byte);
            let old_end_position = Point::new(end_line_idx, old_end_byte - end_line_byte);

            let content_length = content.len_chars();
            if start_idx == content_length {
                content.append(Rope::from_str(change.text.as_str()));
            } else {
                content.remove(start_idx..end_idx);
                if !change.text.is_empty() {
                    content.insert(start_idx, change.text.as_str());
                }
            }

            let newlines = change.text.matches('\n').count();
            let new_end_row = start_position.row + newlines;
            let new_end_col = match change.text.rsplit_once('\n') {
                Some((_, after_nl)) => after_nl.len(),
                None => start_position.column + change.text.len(),
            };

            self.tree.edit(&InputEdit {
                start_byte,
                old_end_byte,
                new_end_byte: start_byte + change.text.len(),
                start_position,
                old_end_position,
                new_end_position: Point::new(new_end_row, new_end_col),
            });
        }

        self.tree = PARSER
            .lock()
            .await
            .parse(self.content.to_string().as_str(), Some(&self.tree))
            .await;
    }

    fn read_node(&self, node: &Node) -> String {
        self.content
            .byte_slice(node.byte_range())
            .chunks()
            .collect()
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
