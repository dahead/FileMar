//! The workspace's model: modules, types with their impl blocks and the name resolution the checks need (imports,
//! `crate::`/`super::`/`self::` paths, re-exports). Types are resolved by name as in docs/architecture.md A.0: an
//! import in the using module, else the nearest definition in it or an enclosing module, else the only one in the
//! crate.

use crate::facts::{FieldFact, Receiver};
use crate::source::Workspace;
use std::collections::{HashMap, HashSet};

/// An inherent or trait impl block of a type, in some file.
pub(crate) struct ImplAt {
    pub(crate) file: usize,
    pub(crate) line: usize,
    pub(crate) items: usize,
}

pub(crate) struct TypeInfo {
    pub(crate) target: usize,
    pub(crate) module: Vec<String>,
    pub(crate) name: String,
    pub(crate) file: usize,
    pub(crate) line: usize,
    pub(crate) is_struct: bool,
    pub(crate) fields: Vec<FieldFact>,
    /// Inherent functions over all inherent impl blocks.
    pub(crate) methods: usize,
    /// Has an inherent `&mut self` method: an object.
    pub(crate) mutates: bool,
    /// Inherent impl blocks.
    pub(crate) impls: Vec<ImplAt>,
}

/// Where a path lands: a module, and the item named in it (if the path goes past the module).
pub(crate) struct Resolved {
    pub(crate) module: Vec<String>,
    pub(crate) item: Option<String>,
}

type ModKey = (usize, Vec<String>);

pub(crate) struct Model {
    pub(crate) ws: Workspace,
    pub(crate) types: Vec<TypeInfo>,
    /// Module → the file that holds it (inline modules map to their file).
    pub(crate) modules: HashMap<ModKey, usize>,
    /// (module, local name) → the path the import names, as written.
    pub(crate) imports: HashMap<(ModKey, String), Vec<String>>,
    pub(crate) by_path: HashMap<(ModKey, String), usize>,
    pub(crate) by_name: HashMap<(usize, String), Vec<usize>>,
}

impl Model {
    pub(crate) fn build(ws: Workspace) -> Model {
        let index = index(&ws);
        let mut model = Model {
            types: index.types,
            modules: index.modules,
            imports: index.imports,
            by_path: index.by_path,
            by_name: index.by_name,
            ws,
        };
        for (id, at, fns, mutates) in model.inherent_impls() {
            let ty = &mut model.types[id];
            ty.methods += fns;
            ty.mutates |= mutates;
            ty.impls.push(at);
        }
        model
    }

    /// Every inherent impl block with its type: (type, block, functions, has a `&mut self` function).
    fn inherent_impls(&self) -> Vec<(usize, ImplAt, usize, bool)> {
        let mut found = Vec::new();
        for (ix, file) in self.ws.files.iter().enumerate() {
            for imp in file.facts.impls.iter().filter(|i| i.inherent) {
                if let Some(id) = self.resolve_type(file.target, &imp.module, &imp.self_ty) {
                    let mutates = imp.fns.contains(&Receiver::Mut);
                    let at = ImplAt { file: ix, line: imp.line, items: imp.items.max(1) };
                    found.push((id, at, imp.fns.len(), mutates));
                }
            }
        }
        found
    }

    pub(crate) fn is_module(&self, target: usize, module: &[String]) -> bool {
        self.modules.contains_key(&(target, module.to_vec()))
    }

    /// The type `name` as seen from `module`.
    pub(crate) fn resolve_type(&self, target: usize, module: &[String], name: &str) -> Option<usize> {
        if let Some(path) = self.imports.get(&((target, module.to_vec()), name.to_owned())) {
            let found = self.resolve(target, module, path).and_then(|r| {
                let item = r.item?;
                self.by_path.get(&((target, r.module), item)).copied()
            });
            if found.is_some() {
                return found;
            }
        }
        let mut scope = module.to_vec();
        loop {
            if let Some(id) = self.by_path.get(&((target, scope.clone()), name.to_owned())) {
                return Some(*id);
            }
            if scope.pop().is_none() {
                break;
            }
        }
        match self.by_name.get(&(target, name.to_owned())).map(Vec::as_slice) {
            Some([only]) => Some(*only),
            _ => None,
        }
    }

    /// Where `segments`, written in `module`, lands inside the same crate; `None` for other crates, the standard
    /// library and names this model does not know.
    pub(crate) fn resolve(&self, target: usize, module: &[String], segments: &[String]) -> Option<Resolved> {
        self.resolve_depth(target, module, segments, 0)
    }

    fn resolve_depth(&self, target: usize, module: &[String], segments: &[String], depth: usize) -> Option<Resolved> {
        let first = segments.first()?;
        let (mut base, rest): (Vec<String>, &[String]) = match first.as_str() {
            "crate" => (Vec::new(), &segments[1..]),
            "self" => (module.to_vec(), &segments[1..]),
            "super" => {
                let mut base = module.to_vec();
                let supers = segments.iter().take_while(|s| *s == "super").count();
                for _ in 0..supers {
                    base.pop()?;
                }
                (base, &segments[supers..])
            }
            "Self" => return None,
            name => {
                let mut child = module.to_vec();
                child.push(name.to_owned());
                if self.is_module(target, &child) {
                    (child, &segments[1..])
                } else {
                    let import = self.imports.get(&((target, module.to_vec()), name.to_owned()))?;
                    if depth > 8 || import.first() == Some(first) && import.len() == 1 {
                        return None;
                    }
                    let mut joined = import.clone();
                    joined.extend_from_slice(&segments[1..]);
                    return self.resolve_depth(target, module, &joined, depth + 1);
                }
            }
        };
        let mut rest = rest.iter();
        for segment in rest.by_ref() {
            base.push(segment.clone());
            if !self.is_module(target, &base) {
                let item = base.pop();
                return self.follow_reexport(target, base, item, depth);
            }
        }
        Some(Resolved { module: base, item: None })
    }

    /// An item that a module only re-exports (`pub use child::X`) lands where it is defined.
    fn follow_reexport(
        &self,
        target: usize,
        module: Vec<String>,
        item: Option<String>,
        depth: usize,
    ) -> Option<Resolved> {
        let Some(name) = &item else { return Some(Resolved { module, item }) };
        let defined = self.by_path.contains_key(&((target, module.clone()), name.clone()));
        match self.imports.get(&((target, module.clone()), name.clone())) {
            Some(path) if !defined && depth <= 8 => {
                self.resolve_depth(target, &module, path, depth + 1).or(Some(Resolved { module, item }))
            }
            _ => Some(Resolved { module, item }),
        }
    }

    /// The display path of a type: `filemar::app::Root`.
    pub(crate) fn type_path(&self, id: usize) -> String {
        let ty = &self.types[id];
        module_path(&self.ws.targets[ty.target].name, &ty.module, Some(&ty.name))
    }

    /// The key of a type's findings: `filemar::Root` when no other type of the crate has its name, so moving it to
    /// another module keeps its baseline line; the full path otherwise.
    pub(crate) fn type_key(&self, id: usize) -> String {
        let ty = &self.types[id];
        match self.by_name.get(&(ty.target, ty.name.clone())).map(Vec::len) {
            Some(1) => module_path(&self.ws.targets[ty.target].name, &[], Some(&ty.name)),
            _ => self.type_path(id),
        }
    }

    /// Named fields that belong to exactly one struct in the workspace: field name → type.
    pub(crate) fn unique_fields(&self) -> HashMap<&str, usize> {
        let mut owners: HashMap<&str, HashSet<usize>> = HashMap::new();
        for (id, ty) in self.types.iter().enumerate() {
            for name in ty.fields.iter().filter_map(|f| f.name.as_deref()) {
                owners.entry(name).or_default().insert(id);
            }
        }
        owners.into_iter().filter(|(_, o)| o.len() == 1).filter_map(|(n, o)| Some((n, *o.iter().next()?))).collect()
    }
}

#[derive(Default)]
struct Index {
    types: Vec<TypeInfo>,
    modules: HashMap<ModKey, usize>,
    imports: HashMap<(ModKey, String), Vec<String>>,
    by_path: HashMap<(ModKey, String), usize>,
    by_name: HashMap<(usize, String), Vec<usize>>,
}

/// Modules, imports and type definitions of every file.
fn index(ws: &Workspace) -> Index {
    let mut ix = Index::default();
    for (file_ix, file) in ws.files.iter().enumerate() {
        let t = file.target;
        ix.modules.insert((t, file.module.clone()), file_ix);
        for decl in file.facts.mods.iter().filter(|d| d.inline) {
            let mut module = decl.parent.clone();
            module.push(decl.name.clone());
            ix.modules.insert((t, module), file_ix);
        }
        for p in file.facts.paths.iter().filter(|p| p.is_use) {
            if let Some(name) = &p.import_as {
                ix.imports.insert(((t, p.module.clone()), name.clone()), p.segments.clone());
            }
        }
        for ty in &file.facts.types {
            let key = ((t, ty.module.clone()), ty.name.clone());
            if ix.by_path.contains_key(&key) {
                continue; // the other side of a `cfg`
            }
            let id = ix.types.len();
            ix.by_path.insert(key, id);
            ix.by_name.entry((t, ty.name.clone())).or_default().push(id);
            ix.types.push(TypeInfo {
                target: t,
                module: ty.module.clone(),
                name: ty.name.clone(),
                file: file_ix,
                line: ty.line,
                is_struct: ty.is_struct,
                fields: ty.fields.iter().map(|f| FieldFact { name: f.name.clone(), private: f.private }).collect(),
                methods: 0,
                mutates: false,
                impls: Vec::new(),
            });
        }
    }
    ix
}

/// `crate::a::b::Item` as `crate_name::a::b::Item`.
pub(crate) fn module_path(crate_name: &str, module: &[String], item: Option<&str>) -> String {
    let mut out = crate_name.to_owned();
    for part in module.iter().map(String::as_str).chain(item) {
        out.push_str("::");
        out.push_str(part);
    }
    out
}
