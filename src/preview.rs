use clin_core::{
    markdown::structure::options,
    outline::parse::{NodeKind, parse_outline},
};
use comrak::{
    Arena,
    nodes::{ListType, Node, NodeValue as Value},
    parse_document,
};
use std::collections::HashMap;

const RICH_BYTES: usize = 1024 * 1024;
const MAX_BLOCKS: usize = 8192;
const MAX_LINE: usize = 8192;

pub struct Preview {
    pub title: String,
    pub revision: String,
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    pub excerpt: bool,
}

pub struct Heading {
    pub title: String,
    pub level: u8,
    pub index: usize,
}

#[derive(Default)]
pub struct Block {
    pub source_line: usize,
    pub text: String,
    pub runs: Vec<(usize, Style)>,
    pub heading: u8,
    pub indent: usize,
    pub quote: bool,
    pub code: bool,
    pub rule: bool,
}

#[derive(Default, Clone, Copy)]
pub struct Style {
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    pub code: bool,
}

impl Block {
    fn push(&mut self, text: &str, style: Style) {
        if !text.is_empty() {
            self.text.push_str(text);
            self.runs.push((text.len(), style));
        }
    }

    fn inline(&mut self, node: Node<'_>, mut style: Style, depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        let data = node.data.borrow();
        match &data.value {
            Value::Strong => style.strong = true,
            Value::Emph => style.emphasis = true,
            Value::Strikethrough => style.strike = true,
            Value::Code(code) => self.push(
                &code.literal,
                Style {
                    code: true,
                    ..style
                },
            ),
            Value::Text(text) => self.push(text, style),
            Value::HtmlInline(text) => self.push(text, style),
            Value::SoftBreak => self.push(" ", style),
            Value::LineBreak => self.push("\n", style),
            Value::Image(_) => self.push(
                if node.first_child().is_some() {
                    "Image: "
                } else {
                    "[Image]"
                },
                style,
            ),
            Value::Link(link) if node.first_child().is_none() => self.push(&link.url, style),
            Value::WikiLink(link) if node.first_child().is_none() => self.push(&link.url, style),
            Value::FootnoteReference(note) => self.push(&format!("[^{}]", note.name), style),
            _ => {}
        }
        for child in node.children() {
            self.inline(child, style, depth + 1)?;
        }
        (self.text.len() <= 32768 && self.runs.len() <= 4096).then_some(())
    }
}

struct Markdown<'a> {
    lines: Vec<&'a str>,
    blocks: Vec<Block>,
    anchors: HashMap<usize, usize>,
}

impl Markdown<'_> {
    fn walk(
        &mut self,
        node: Node<'_>,
        indent: usize,
        quote: bool,
        depth: usize,
        marker: &mut String,
    ) -> Option<()> {
        if depth > 64 || self.blocks.len() >= MAX_BLOCKS {
            return None;
        }
        let data = node.data.borrow();
        let start = data.sourcepos.start.line;
        let mut block = Block {
            source_line: start,
            indent,
            quote,
            ..Default::default()
        };
        match &data.value {
            Value::Document
            | Value::BlockQuote
            | Value::List(_)
            | Value::Item(_)
            | Value::TaskItem(_) => {
                let quote = quote || matches!(data.value, Value::BlockQuote);
                for (i, child) in node.children().enumerate() {
                    if let Value::List(list) = &data.value {
                        let mut label = match &child.data.borrow().value {
                            Value::TaskItem(t) if t.symbol.is_some() => "[x] ".into(),
                            Value::TaskItem(_) => "[ ] ".into(),
                            _ if list.list_type == ListType::Ordered => {
                                format!("{}. ", list.start + i)
                            }
                            _ => "•  ".into(),
                        };
                        self.walk(child, indent + 1, quote, depth + 1, &mut label)?;
                    } else {
                        self.walk(child, indent, quote, depth + 1, marker)?;
                    }
                }
                return Some(());
            }
            _ => {}
        }
        block.push(marker, Style::default());
        marker.clear();
        match &data.value {
            Value::Paragraph | Value::Heading(_) => {
                if let Value::Heading(h) = &data.value {
                    block.heading = h.level;
                    self.anchors.insert(start, self.blocks.len());
                }
                block.inline(node, Style::default(), 0)?;
            }
            Value::ThematicBreak => block.rule = true,
            _ => {
                block.code = true;
                let source = match &data.value {
                    Value::CodeBlock(code) => code
                        .literal
                        .strip_suffix('\n')
                        .unwrap_or(&code.literal)
                        .to_string(),
                    _ => self
                        .lines
                        .get(start.checked_sub(1)?..data.sourcepos.end.line)?
                        .join("\n"),
                };
                if source.len() > 32768 {
                    return None;
                }
                block.push(&source, Style::default());
            }
        }
        self.blocks.push(block);
        Some(())
    }
}

impl Preview {
    pub fn new(title: String, revision: String, body: &str, markdown: bool, outline: bool) -> Self {
        let mut preview = Self {
            title,
            revision,
            blocks: vec![],
            headings: vec![],
            excerpt: false,
        };
        let body = body.strip_prefix('\u{feff}').unwrap_or(body);
        let budget = body.len() <= RICH_BYTES
            && body.lines().take(MAX_BLOCKS + 1).count() <= MAX_BLOCKS
            && body.lines().all(|l| l.len() <= MAX_LINE);
        if budget && markdown {
            let mut md = Markdown {
                lines: body.lines().collect(),
                blocks: vec![],
                anchors: HashMap::new(),
            };
            let arena = Arena::new();
            let root = parse_document(&arena, body, &options());
            if md.walk(root, 0, false, 0, &mut String::new()).is_some() {
                preview.blocks = md.blocks;
                if outline && !md.anchors.is_empty() {
                    for node in parse_outline(&preview.title, body) {
                        if let NodeKind::Header { level, title } = node.kind
                            && level > 0
                            && let Some(&index) = md.anchors.get(&node.line)
                        {
                            preview.headings.push(Heading {
                                title,
                                level,
                                index,
                            });
                        }
                    }
                }
                return preview;
            }
        }
        preview.excerpt = !budget || markdown;
        let text = if preview.excerpt {
            &body[..body.floor_char_boundary(32 * 1024)]
        } else {
            body
        };
        for (index, line) in text.split_terminator('\n').take(MAX_BLOCKS).enumerate() {
            let mut rest = line.strip_suffix('\r').unwrap_or(line);
            loop {
                let (part, tail) = rest.split_at(rest.floor_char_boundary(MAX_LINE));
                let mut block = Block {
                    source_line: index + 1,
                    ..Default::default()
                };
                block.push(part, Style::default());
                preview.blocks.push(block);
                if tail.is_empty() {
                    break;
                }
                rest = tail;
            }
        }
        preview
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn render(s: &str) -> Preview {
        Preview::new("Test".into(), "rev".into(), s, true, true)
    }
    #[test]
    fn headings_target_body_blocks_not_titles() {
        let p = render("\u{feff}# 同じ\r\n\r\n```\n# Hidden\n```\n\n> ## Nested\n\n同じ\n====\n");
        assert_eq!(
            p.headings
                .iter()
                .map(|h| h.title.as_str())
                .collect::<Vec<_>>(),
            ["同じ", "Nested", "同じ"]
        );
        assert_eq!(p.headings[2].index, 3);
        assert!(p.blocks[2].quote);
        assert_eq!(p.blocks[1].text, "# Hidden");
        assert!(
            Preview::new("".into(), "".into(), "# Hi", true, false)
                .headings
                .is_empty()
        );
    }
    #[test]
    fn inert_content_styles_and_nested_lists() {
        let p = render(
            "1. **Bold** *word* ~~old~~ `code`\n   - [x] Done\n\n![alt](https://example.org) [label](javascript:bad)\n\n<script>bad()</script>\n\n| key |\n| --- |\n| value |\n\n---",
        );
        assert!(p.blocks[0].runs.iter().any(|r| r.1.strong));
        assert!(p.blocks[0].runs.iter().any(|r| r.1.strike));
        assert!(p.blocks[0].runs.iter().any(|r| r.1.code));
        assert!(p.blocks[0].runs.iter().any(|r| r.1.emphasis));
        assert_eq!(p.blocks[1].text, "[x] Done");
        assert_eq!(p.blocks[1].indent, 2);
        assert_eq!(p.blocks[2].text, "Image: alt label");
        assert!(p.blocks[3].text.contains("<script>"));
        assert!(p.blocks[4].text.contains("| value |"));
        assert!(p.blocks[5].rule);
    }
    #[test]
    fn plain_text_and_budgets() {
        let p = Preview::new("".into(), "".into(), "# Heading\r\n\n", false, true);
        assert_eq!(p.blocks[0].text, "# Heading");
        assert_eq!(p.blocks.len(), 2);
        assert!(p.headings.is_empty());
        for body in ["字".repeat(500000), "x\n".repeat(9000), "a".repeat(9000)] {
            let p = render(&body);
            assert!(p.excerpt);
            assert!(p.blocks.iter().map(|b| b.text.len()).sum::<usize>() <= 32768);
        }
    }
}
