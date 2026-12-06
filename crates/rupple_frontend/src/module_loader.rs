use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use crate::{
    Visibility,
    error::{FrontendError, ModuleLoadError, Result},
    module::ModuleId,
    parse::{Lexer, Parser, RawCrate, RawItemKind, RawModule, RawName},
    source::{DiagCtx, Span},
};

/// A source file successfully obtained by a [`SourceProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSource {
    /// Canonical identity of the loaded file. A provider must return the same
    /// path for the same file, even when it was requested through another path.
    /// The loader uses this to detect cycles and duplicate source loads.
    pub path: PathBuf,
    /// The complete source text used by the lexer and parser.
    pub text: String,
}

/// The host-side failure that prevented a source file from being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLoadError {
    pub message: String,
}

/// Supplies source text without tying the frontend to a filesystem or host
/// environment. A filesystem provider, editor buffer, or in-memory provider can
/// all implement this interface.
pub trait SourceProvider {
    /// Load the file requested by the module loader.
    ///
    /// `requested_path` is the path selected by Rupple's module convention.
    /// On success, return the text and a stable canonical path for that file.
    fn load(&mut self, requested_path: &Path)
    -> std::result::Result<LoadedSource, SourceLoadError>;
}

struct LoaderState<'a, P> {
    provider: &'a mut P,
    // One context for the entire crate: spans in every parsed module refer to
    // source IDs registered here.
    diag_ctx: &'a mut DiagCtx,
    // ModuleId(n) refers to modules[n]. Reserve a slot before recursing so a
    // parent has a stable ID while its children are being loaded; fill it after.
    modules: Vec<Option<RawModule>>,
    // Paths on the current recursive chain. A repeat here is a module cycle.
    active_paths: HashSet<PathBuf>,
    // Every canonical file encountered during this crate load. A repeat here
    // (but not on the active chain) is a duplicate source inclusion.
    seen_paths: HashSet<PathBuf>,
}

/// Load and parse the root source and every module declared beneath it.
///
/// The returned raw crate preserves modules as separate nodes and keeps every
/// source file in the shared diagnostic context. This remains crate-private:
/// callers outside the frontend should eventually use its checked-crate API,
/// not consume raw syntax trees.
pub(crate) fn load_crate<P: SourceProvider>(
    provider: &mut P,
    root_path: &Path,
    diag_ctx: &mut DiagCtx,
) -> Result<RawCrate> {
    let mut state = LoaderState {
        provider,
        diag_ctx,
        modules: Vec::new(),
        active_paths: HashSet::new(),
        seen_paths: HashSet::new(),
    };

    let root = state.load_module(root_path, None, None, None, None)?;

    let modules = state
        .modules
        .into_iter()
        .enumerate()
        .map(|(index, slot)| {
            slot.ok_or_else(|| {
                FrontendError::ModuleLoad(ModuleLoadError::InternalInvariant {
                    message: format!("reserved module slot {index} was never filled"),
                })
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(RawCrate {
        root,
        modules: modules.into_boxed_slice(),
    })
}

impl<P: SourceProvider> LoaderState<'_, P> {
    /// Load and parse one file, then recursively load its declared child modules.
    ///
    /// `requested_path` locates this module's source file. `parent` is the ID of
    /// the module containing its `mod name;` declaration. `name` is that
    /// declaration's spanned identifier (not a path); both are absent for root.
    fn load_module(
        &mut self,
        requested_path: &Path,
        parent: Option<ModuleId>,
        name: Option<RawName>,
        visibility: Option<Visibility>,
        declaration_span: Option<Span>,
    ) -> Result<ModuleId> {
        let loaded = self.provider.load(requested_path).map_err(|error| {
            FrontendError::ModuleLoad(ModuleLoadError::Source {
                requested_path: requested_path.to_path_buf(),
                message: error.message,
                span: name.as_ref().map(|name| name.span),
            })
        })?;
        let canonical_path = loaded.path.clone();

        // Check the active recursion chain first: a previously seen file that
        // is still active is specifically a cycle, not just a duplicate.
        if self.active_paths.contains(&canonical_path) {
            return Err(FrontendError::ModuleLoad(ModuleLoadError::Cycle {
                canonical_path,
                span: name.as_ref().map(|name| name.span),
            }));
        }

        if self.seen_paths.contains(&canonical_path) {
            return Err(FrontendError::ModuleLoad(
                ModuleLoadError::DuplicateSource {
                    canonical_path,
                    span: name.as_ref().map(|name| name.span),
                },
            ));
        }

        // The ID is the next vector index. Reserve it before descending so all
        // children can store this module as their parent.
        let id = ModuleId::new(self.modules.len());
        self.modules.push(None);
        self.seen_paths.insert(canonical_path.clone());
        self.active_paths.insert(canonical_path.clone());

        // Register every file in the same context before lexing so all token
        // and AST spans retain the correct source identity.
        let source_id = self.diag_ctx.add_source(
            canonical_path.to_string_lossy().into_owned(),
            loaded.text.clone(),
        );

        let lexed = Lexer::new(&loaded.text, source_id).lex()?;
        let parsed = Parser::new(lexed, source_id).parse_module()?;
        let child_directory = child_module_directory(&canonical_path, name.as_ref());

        // Module declarations stay in this module's AST. Loading a child adds
        // its own RawModule entry; it does not flatten the child's items here.
        for item in parsed.items.iter() {
            if let RawItemKind::ModuleDecl {
                name: child_name,
                visibility,
            } = &item.node
            {
                let child_path = module_file_path(&child_directory, &child_name.node);
                self.load_module(
                    &child_path,
                    Some(id),
                    Some(child_name.clone()),
                    Some(*visibility),
                    Some(child_name.span),
                )?;
            }
        }

        // All descendants are now complete, so this file is no longer on the
        // recursion chain and its reserved module-table slot can be filled.
        self.active_paths.remove(&canonical_path);
        let module_index = id.index();
        self.modules[module_index] = Some(RawModule {
            id,
            parent,
            name,
            visibility,
            declaration_span,
            source: parsed.source,
            items: parsed.items,
        });

        Ok(id)
    }
}

/// Apply Rupple's current module-file convention: a declaration `mod math;`
/// requests a sibling file named `math.rpl` in the containing module directory.
fn module_file_path(module_directory: &Path, module_name: &str) -> PathBuf {
    module_directory.join(format!("{module_name}.rpl"))
}

/// Compute where this module's children live. The root's child modules sit next
/// to the root file; a named module's children sit under a directory named after
/// that module (for example, `math.rpl` declares children under `math/`).
fn child_module_directory(canonical_path: &Path, name: Option<&RawName>) -> PathBuf {
    let parent_directory = canonical_path.parent().unwrap_or_else(|| Path::new("."));

    match name {
        // Root modules load their children alongside the root source file.
        None => parent_directory.to_path_buf(),
        // A child module's own children live beneath a directory named after it.
        Some(name) => parent_directory.join(&name.node),
    }
}
