use std::sync::LazyLock;
use tokio::sync::Mutex;
use tree_sitter::{Parser, Tree};

pub struct MangLuaParser {
    parser: Parser,
}

impl MangLuaParser {
    pub async fn parse(&mut self, text: &str, old_tree: Option<&Tree>) -> Tree {
        self.parser
            .parse(text, old_tree)
            .expect("parser language can't be unset")
    }
}

pub static PARSER: LazyLock<Mutex<MangLuaParser>> = LazyLock::new(|| {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_manglua::LANGUAGE.into())
        .expect("unable to load MangLua grammar");
    Mutex::new(MangLuaParser { parser })
});
