//! Item spacing for Rust sources: exactly one blank line between neighbouring items
//! (functions, types, impls, traits, modules, constants) at every nesting level.
//!
//! rustfmt can cap blank lines (`blank_lines_upper_bound = 1`) but cannot require them
//! between items without also forcing them between statements, so this pass supplies the
//! lower bound. It parses with `syn`, so it never touches string literals or macro
//! bodies, and it keeps a run of `use` declarations, of `mod name;` declarations, or of
//! `const`/`static` items as one contiguous block.

use anyhow::Context;
use std::collections::BTreeSet;
use syn::ImplItem;
use syn::Item;
use syn::TraitItem;
use syn::spanned::Spanned;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Use,
    ModuleDeclaration,
    Constant,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    first_line: usize,
    last_line: usize,
    kind: Kind,
}

/// Computes and applies the missing blank lines of one source file.
#[derive(Debug)]
pub(crate) struct ItemSpacing<'a> {
    lines: Vec<&'a str>,
    missing: BTreeSet<usize>,
}

impl<'a> ItemSpacing<'a> {
    pub(crate) fn analyze(source: &'a str) -> anyhow::Result<Self> {
        let file = syn::parse_file(source).context("source does not parse as Rust")?;
        let mut spacing = Self {
            lines: source.split('\n').collect(),
            missing: BTreeSet::new(),
        };

        spacing.visit_items(&file.items);

        Ok(spacing)
    }

    /// 1-based numbers of the lines that need a blank line above them.
    pub(crate) fn violations(&self) -> impl Iterator<Item = usize> + '_ {
        self.missing.iter().copied()
    }

    pub(crate) fn is_clean(&self) -> bool {
        self.missing.is_empty()
    }

    pub(crate) fn fixed(&self) -> String {
        let mut output = Vec::with_capacity(self.lines.len() + self.missing.len());

        for (index, line) in self.lines.iter().enumerate() {
            if self.missing.contains(&(index + 1)) {
                output.push("");
            }

            output.push(line);
        }

        output.join("\n")
    }

    fn visit_items(
        &mut self,
        items: &[Item],
    ) {
        let entries: Vec<Entry> = items.iter().map(Self::item_entry).collect();

        self.check_sequence(&entries);

        for item in items {
            match item {
                Item::Mod(module) => {
                    if let Some((_, nested)) = &module.content {
                        self.visit_items(nested);
                    }
                }
                Item::Impl(block) => {
                    let entries: Vec<Entry> = block.items.iter().map(Self::impl_entry).collect();

                    self.check_sequence(&entries);
                }
                Item::Trait(definition) => {
                    let entries: Vec<Entry> =
                        definition.items.iter().map(Self::trait_entry).collect();

                    self.check_sequence(&entries);
                }
                _ => {}
            }
        }
    }

    fn check_sequence(
        &mut self,
        entries: &[Entry],
    ) {
        for pair in entries.windows(2) {
            let (previous, current) = (pair[0], pair[1]);

            if previous.kind == current.kind && current.kind != Kind::Other {
                continue;
            }

            let start = self.leading_comment_start(current.first_line, previous.last_line);

            if start > 1 && start - 1 == previous.last_line {
                self.missing.insert(start);
            }
        }
    }

    /// Moves the start of an item up over the plain `//` comments glued to it, so the
    /// blank line goes above the comment rather than between comment and item.
    fn leading_comment_start(
        &self,
        first_line: usize,
        floor: usize,
    ) -> usize {
        let mut start = first_line;

        while start > floor + 1 && self.line(start - 1).trim_start().starts_with("//") {
            start -= 1;
        }

        start
    }

    fn line(
        &self,
        number: usize,
    ) -> &str {
        self.lines.get(number - 1).copied().unwrap_or_default()
    }

    fn item_entry(item: &Item) -> Entry {
        let kind = match item {
            Item::Use(_) => Kind::Use,
            Item::Mod(module) if module.content.is_none() => Kind::ModuleDeclaration,
            Item::Const(_) | Item::Static(_) => Kind::Constant,
            _ => Kind::Other,
        };

        Self::entry(item, kind)
    }

    fn impl_entry(item: &ImplItem) -> Entry {
        Self::entry(item, Kind::Other)
    }

    fn trait_entry(item: &TraitItem) -> Entry {
        Self::entry(item, Kind::Other)
    }

    fn entry(
        node: &impl Spanned,
        kind: Kind,
    ) -> Entry {
        let span = node.span();

        Entry {
            first_line: span.start().line,
            last_line: span.end().line,
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(source: &str) -> String {
        ItemSpacing::analyze(source).unwrap().fixed()
    }

    #[test]
    fn inserts_blank_line_between_adjacent_items() {
        let source = "struct A;\nimpl A {\n    fn a() {}\n    fn b() {}\n}\n";
        let expected = "struct A;\n\nimpl A {\n    fn a() {}\n\n    fn b() {}\n}\n";

        assert_eq!(fix(source), expected);
    }

    #[test]
    fn keeps_use_and_module_declaration_runs_contiguous() {
        let source = "mod a;\nmod b;\nuse std::fmt;\nuse std::io;\nfn f() {}\n";
        let expected = "mod a;\nmod b;\n\nuse std::fmt;\nuse std::io;\n\nfn f() {}\n";

        assert_eq!(fix(source), expected);
    }

    #[test]
    fn keeps_constant_runs_contiguous() {
        let source = "const A: u8 = 1;
const B: u8 = 2;
fn f() {}
";
        let expected = "const A: u8 = 1;
const B: u8 = 2;

fn f() {}
";

        assert_eq!(fix(source), expected);
    }

    #[test]
    fn places_blank_line_above_attached_comments_and_attributes() {
        let source = "fn a() {}\n// why b exists\n#[inline]\nfn b() {}\n";
        let expected = "fn a() {}\n\n// why b exists\n#[inline]\nfn b() {}\n";

        assert_eq!(fix(source), expected);
    }

    #[test]
    fn never_touches_string_literals() {
        let source = "const S: &str = \"x\nfn inside() {}\n\";\n\nfn f() {}\n";

        assert!(ItemSpacing::analyze(source).unwrap().is_clean());
    }

    #[test]
    fn leaves_statements_inside_functions_alone() {
        let source = "fn f() {\n    let a = 1;\n    let b = a;\n}\n";

        assert!(ItemSpacing::analyze(source).unwrap().is_clean());
    }
}
