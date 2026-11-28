//! The facts of one source file, collected by a `syn` visitor: modules, types with their fields, impl blocks with
//! their methods, statics, `use` trees, paths, field accesses, thread starts and settings writes. Macros are not
//! expanded; a macro whose body parses as comma-separated expressions (`format!`, `vec!`, `tf!`) is visited as such.

use proc_macro2::{Span, TokenTree};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Fields, ImplItem, Token, Type, UseTree, Visibility};

/// A `mod` declaration, inline or not.
pub(crate) struct ModDecl {
    /// The module that declares it.
    pub(crate) parent: Vec<String>,
    pub(crate) name: String,
    /// `pub mod` without a restriction.
    pub(crate) public: bool,
    pub(crate) inline: bool,
    pub(crate) path_attr: bool,
    pub(crate) line: usize,
}

pub(crate) struct FieldFact {
    pub(crate) name: Option<String>,
    pub(crate) private: bool,
}

pub(crate) struct TypeFact {
    pub(crate) module: Vec<String>,
    pub(crate) name: String,
    pub(crate) is_struct: bool,
    pub(crate) fields: Vec<FieldFact>,
    pub(crate) line: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Receiver {
    None,
    Shared,
    Mut,
    Value,
}

pub(crate) struct ImplFact {
    pub(crate) module: Vec<String>,
    /// The self type's last path segment.
    pub(crate) self_ty: String,
    pub(crate) inherent: bool,
    pub(crate) fns: Vec<Receiver>,
    /// Items in the block (functions, constants, types).
    pub(crate) items: usize,
    pub(crate) line: usize,
}

/// A path as written, with the module it is written in; `use` trees are flattened into one path per leaf.
pub(crate) struct PathFact {
    pub(crate) module: Vec<String>,
    pub(crate) segments: Vec<String>,
    /// For a `use` leaf: the name it brings into scope (`None` for a glob or an `_` rename).
    pub(crate) import_as: Option<String>,
    pub(crate) is_use: bool,
    pub(crate) line: usize,
}

/// A named item at a module and line (statics, field uses).
pub(crate) struct NameAt {
    pub(crate) module: Vec<String>,
    pub(crate) name: String,
    pub(crate) line: usize,
}

#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) mods: Vec<ModDecl>,
    pub(crate) types: Vec<TypeFact>,
    pub(crate) impls: Vec<ImplFact>,
    pub(crate) paths: Vec<PathFact>,
    pub(crate) statics: Vec<NameAt>,
    pub(crate) field_uses: Vec<NameAt>,
    /// Lines that start a thread (`thread::spawn`, `thread::Builder`, `thread::scope`).
    pub(crate) threads: Vec<usize>,
    /// Lines with `update_global::<Shared, _>`.
    pub(crate) settings_writes: Vec<usize>,
}

/// Collects the facts of `file`, whose module path is `module`.
pub(crate) fn collect(file: &syn::File, module: Vec<String>) -> Facts {
    let mut collector = Collector { module, facts: Facts::default() };
    collector.visit_file(file);
    collector.facts
}

struct Collector {
    module: Vec<String>,
    facts: Facts,
}

fn line(span: Span) -> usize {
    span.start().line
}

fn is_thread_start(segments: &[String]) -> bool {
    segments.windows(2).any(|w| w[0] == "thread" && matches!(w[1].as_str(), "spawn" | "Builder" | "scope"))
}

impl Collector {
    fn add_path(&mut self, segments: Vec<String>, import_as: Option<String>, is_use: bool, line: usize) {
        if is_thread_start(&segments) {
            self.facts.threads.push(line);
        }
        let module = self.module.clone();
        self.facts.paths.push(PathFact { module, segments, import_as, is_use, line });
    }

    fn add_use(&mut self, tree: &UseTree, prefix: &mut Vec<String>, at: usize) {
        match tree {
            UseTree::Path(p) => {
                prefix.push(p.ident.to_string());
                self.add_use(&p.tree, prefix, at);
                prefix.pop();
            }
            UseTree::Name(n) if n.ident == "self" => {
                let name = prefix.last().cloned();
                self.add_path(prefix.clone(), name, true, at);
            }
            UseTree::Name(n) => {
                let mut full = prefix.clone();
                full.push(n.ident.to_string());
                self.add_path(full, Some(n.ident.to_string()), true, at);
            }
            UseTree::Rename(r) => {
                let mut full = prefix.clone();
                if r.ident != "self" {
                    full.push(r.ident.to_string());
                }
                let name = (r.rename != "_").then(|| r.rename.to_string());
                self.add_path(full, name, true, at);
            }
            UseTree::Glob(_) => self.add_path(prefix.clone(), None, true, at),
            UseTree::Group(g) => g.items.iter().for_each(|t| self.add_use(t, prefix, at)),
        }
    }

    /// `thread_local! { static NAME: … }`: every `static` followed by a name.
    fn thread_locals(&mut self, tokens: proc_macro2::TokenStream) {
        let mut after_static = false;
        for token in tokens {
            match token {
                TokenTree::Ident(i) if i == "static" => after_static = true,
                TokenTree::Ident(i) if after_static && i != "ref" && i != "mut" => {
                    after_static = false;
                    let module = self.module.clone();
                    self.facts.statics.push(NameAt { module, name: i.to_string(), line: line(i.span()) });
                }
                TokenTree::Group(g) => self.thread_locals(g.stream()),
                _ => {}
            }
        }
    }
}

fn fields(fields: &Fields) -> Vec<FieldFact> {
    fields
        .iter()
        .map(|f| FieldFact {
            name: f.ident.as_ref().map(ToString::to_string),
            private: matches!(f.vis, Visibility::Inherited),
        })
        .collect()
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        self.facts.mods.push(ModDecl {
            parent: self.module.clone(),
            name: i.ident.to_string(),
            public: matches!(i.vis, Visibility::Public(_)),
            inline: i.content.is_some(),
            path_attr: i.attrs.iter().any(|a| a.path().is_ident("path")),
            line: line(i.ident.span()),
        });
        if let Some((_, items)) = &i.content {
            self.module.push(i.ident.to_string());
            items.iter().for_each(|item| self.visit_item(item));
            self.module.pop();
        }
    }

    fn visit_item_struct(&mut self, i: &'ast syn::ItemStruct) {
        let (module, name, line) = (self.module.clone(), i.ident.to_string(), line(i.ident.span()));
        self.facts.types.push(TypeFact { module, name, is_struct: true, fields: fields(&i.fields), line });
        visit::visit_item_struct(self, i);
    }

    fn visit_item_enum(&mut self, i: &'ast syn::ItemEnum) {
        let (module, name, line) = (self.module.clone(), i.ident.to_string(), line(i.ident.span()));
        self.facts.types.push(TypeFact { module, name, is_struct: false, fields: Vec::new(), line });
        visit::visit_item_enum(self, i);
    }

    fn visit_item_union(&mut self, i: &'ast syn::ItemUnion) {
        let fields = i.fields.named.iter().map(|f| FieldFact {
            name: f.ident.as_ref().map(ToString::to_string),
            private: matches!(f.vis, Visibility::Inherited),
        });
        let (module, name, line) = (self.module.clone(), i.ident.to_string(), line(i.ident.span()));
        self.facts.types.push(TypeFact { module, name, is_struct: true, fields: fields.collect(), line });
        visit::visit_item_union(self, i);
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        let self_ty = match &*i.self_ty {
            Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        if let Some(self_ty) = self_ty {
            let fns = i.items.iter().filter_map(|item| match item {
                ImplItem::Fn(f) => Some(match f.sig.receiver() {
                    None => Receiver::None,
                    Some(r) => match &*r.ty {
                        Type::Reference(t) if t.mutability.is_some() => Receiver::Mut,
                        Type::Reference(_) => Receiver::Shared,
                        _ => Receiver::Value,
                    },
                }),
                _ => None,
            });
            self.facts.impls.push(ImplFact {
                module: self.module.clone(),
                self_ty,
                inherent: i.trait_.is_none(),
                fns: fns.collect(),
                items: i.items.len(),
                line: line(i.impl_token.span),
            });
        }
        visit::visit_item_impl(self, i);
    }

    fn visit_item_static(&mut self, i: &'ast syn::ItemStatic) {
        let (module, name) = (self.module.clone(), i.ident.to_string());
        self.facts.statics.push(NameAt { module, name, line: line(i.ident.span()) });
        visit::visit_item_static(self, i);
    }

    fn visit_item_use(&mut self, i: &'ast syn::ItemUse) {
        self.add_use(&i.tree, &mut Vec::new(), line(i.span()));
    }

    fn visit_path(&mut self, p: &'ast syn::Path) {
        if p.segments.len() >= 2 && p.leading_colon.is_none() {
            let segments = p.segments.iter().map(|s| s.ident.to_string()).collect();
            self.add_path(segments, None, false, line(p.span()));
        }
        visit::visit_path(self, p);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        visit::visit_macro(self, m);
        if m.path.is_ident("thread_local") {
            self.thread_locals(m.tokens.clone());
        } else if let Ok(exprs) = m.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated) {
            exprs.iter().for_each(|e| self.visit_expr(e));
        }
    }

    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        if m.method == "update_global" {
            let shared = m.turbofish.iter().flat_map(|t| t.args.first()).any(|arg| match arg {
                syn::GenericArgument::Type(Type::Path(p)) => {
                    p.path.segments.last().is_some_and(|s| s.ident == "Shared")
                }
                _ => false,
            });
            if shared {
                self.facts.settings_writes.push(line(m.method.span()));
            }
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_field(&mut self, f: &'ast syn::ExprField) {
        if let syn::Member::Named(name) = &f.member {
            let module = self.module.clone();
            self.facts.field_uses.push(NameAt { module, name: name.to_string(), line: line(name.span()) });
        }
        visit::visit_expr_field(self, f);
    }
}
