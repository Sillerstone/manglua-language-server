use crate::parser::PARSER;
use ropey::Rope;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use tokio::sync::RwLock;
use tower_lsp_server::ls_types::{TextDocumentContentChangeEvent, Uri};
use tracing::info;
use tree_sitter::{InputEdit, Point, Tree};

struct Document {
    content: Rope,
    tree: Tree,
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
                tree: PARSER.lock().await.parse(content, None).await,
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
                    document.tree.edit(&InputEdit {
                        start_byte: start_idx_bytes,
                        old_end_byte,
                        new_end_byte: start_idx_bytes + change.text.len(),
                        start_position: Point::new(
                            range.start.line as usize,
                            range.start.character as usize,
                        ),
                        old_end_position: Point::new(
                            range.end.line as usize,
                            range.end.character as usize,
                        ),
                        new_end_position,
                    });
                }
            }

            document.tree = PARSER
                .lock()
                .await
                .parse(document.content.to_string().as_str(), Some(&document.tree))
                .await;

            const LUA_FUNCTIONS_QUERY: &str = r#"
            (function_declaration
              name: (_) @fn.name)
            "#;
            {
                let query =
                    Query::new(&tree_sitter_manglua::LANGUAGE.into(), LUA_FUNCTIONS_QUERY).unwrap();
                let names = query.capture_names();
                let mut cursor = QueryCursor::new();
                let mut matches =
                    cursor.matches(&query, document.tree.root_node(), |node: Node| {
                        let bytes = document.content.byte_slice(node.byte_range());
                        let chunks: Vec<&[u8]> =
                            bytes.chunks().map(|chunk| chunk.as_bytes()).collect();
                        chunks.into_iter()
                    });
                while let Some(query_match) = matches.next() {
                    for capture in query_match.captures() {
                        info!(
                            "{}",
                            document
                                .content
                                .byte_slice(capture.node.byte_range())
                                .as_str()
                                .unwrap()
                        );
                    }
                }
            }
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
