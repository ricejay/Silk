/// Coarse token classes; they line up with the syntax colors of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Keyword,
    String,
    Comment,
    Function,
    TypeName,
    Number,
    Constant,
    Attribute,
    MacroName,
    Operator,
}

impl Group {
    pub(crate) fn from_capture(capture: &str, node_kind: &str) -> Option<Self> {
        match (capture, node_kind) {
            ("constant.builtin", "integer_literal" | "float_literal") => Some(Self::Number),
            (name, _) => Self::from_capture_name(name),
        }
    }

    fn from_capture_name(name: &str) -> Option<Self> {
        let group = match name {
            "keyword" | "variable.builtin" => Self::Keyword,
            "string" | "string.special" => Self::String,
            "string.special.key" => Self::Attribute,
            "comment" | "comment.documentation" => Self::Comment,
            "function" | "function.method" | "function.builtin" => Self::Function,
            "function.macro" => Self::MacroName,
            "type" | "type.builtin" | "constructor" => Self::TypeName,
            "constant" | "constant.builtin" | "boolean" | "escape" => Self::Constant,
            "number" => Self::Number,
            "attribute" => Self::Attribute,
            "operator"
            | "punctuation.bracket"
            | "punctuation.delimiter"
            | "punctuation.special" => Self::Operator,
            _ => return None,
        };
        Some(group)
    }
}
