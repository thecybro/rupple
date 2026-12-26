//!
//! Rupple module loader uses 2 conventions;
//! ```text
//! // root file: /project/main.rpl
//!
//! mod math;
//! ```
//!
//! When module loader encounters `mod math` or `pub mod math`;
//! it expects the math source file to be either:
//!
//! 1. /project/math.rpl
//!    or  
//! 2. /project/math/mod.rpl
//!
//! In 2; /project/math/mod.rpl can mod the files inside math
//!
//! > [!Note]
//! > Currently, there's no override for the mod.rpl file expected by
//! > rupple compiler; but in future, I am thinking of adding it
//!

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use super::{ModuleId, error::ModuleLoadError};
use crate::{
    Visibility,
    error::{FrontendError, Result},
    parse::{Lexer, Parser, RawCrate, RawItemKind, RawModule, RawName},
    source::{DiagCtx, Span},
};

const FILE_EXTENSION: &str = "rpl";
const MOD_FILE: &str = "mod.rpl";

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLoadErrorKind {
    NotFound,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLoadError {
    pub kind: SourceLoadErrorKind,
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
    ///
    /// # Errors
    ///
    /// Will return error if it detects a cycle, or module was not found or was
    /// ambigious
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
pub(crate) fn crate_loader<P: SourceProvider>(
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

    // First load the source file(not as a module yet)
    let root_source = state.load_source(root_path, None)?;

    // Then get the path of the root file we just loaded
    let root_directory = root_source
        .path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    // We now have the source contet of the root file and its path as well.
    // Now we will actually load it as a module
    let root = state.load_loaded_module(&root_source, &root_directory, None, None, None, None)?;

    // load_loaded_module() gave us the id of the root module because we had passed the
    // root modules path and source to it; which is now stored in root
    // Note that recursion within this method doesn't overwrite our module id, as it is
    // only created and passed internally within the recursive functions
    // Feels like magic sometimes
    //
    // load_loaded_module() also has a side effect; it recursively loads all the module
    // declarations as well; so we can check them out in state.modules
    //
    // Internally; this calls the declared module loader which is responsible for path
    // resolution, and the recursion magic happens; and this fills in the
    // modules field in the state where each modules metadata is filled in their respective
    // id/index in modules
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
    /// Loads any given source file from its path and returns the instance of
    /// [`LoadedSource`] which contains the path given and the loaded text.
    fn load_source(&mut self, requested_path: &Path, span: Option<Span>) -> Result<LoadedSource> {
        self.provider.load(requested_path).map_err(|error| {
            FrontendError::ModuleLoad(ModuleLoadError::Source {
                requested_path: requested_path.to_path_buf(),
                message: error.message,
                span,
            })
        })
    }

    /// The main module loader
    /// Load an already resolved source and recursively load its declarations.
    ///
    /// `module_directory` is where this module's children are resolved. It is
    /// derived from the parent's directory and this module's declared name,
    /// rather than from the selected source file's parent.
    fn load_loaded_module(
        &mut self,
        loaded: &LoadedSource,
        module_directory: &Path,
        parent: Option<ModuleId>,
        name: Option<RawName>,
        visibility: Option<Visibility>,
        declaration_span: Option<Span>,
    ) -> Result<ModuleId> {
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

        // Module declarations stay in this module's AST. Loading a child adds
        // its own RawModule entry; it does not flatten the child's items here.
        //
        // The recursion happens inside this loop;
        // note that we parse only one module/file at a time so the recursion stops
        // when all the items inside that module/file are finished and we move
        // on to the other modules connected via declarations
        for item in &parsed.items {
            if let RawItemKind::ModuleDecl {
                name: child_name,
                visibility,
            } = &item.node
            {
                // Even though we get module id from it,
                // we dont use it
                self.load_declared_module(
                    module_directory,
                    child_name.clone(),
                    Some(id),
                    *visibility,
                    child_name.span,
                )?;
            }
        }

        // All descendants are now complete, so this file is no longer on the
        // recursion chain and its reserved module-table slot can be filled.
        self.active_paths.remove(&canonical_path);
        let module_index = id.index();

        // We loaded this module and its children, so put this module at the
        // index = current module length inside the modules iterator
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

    /// Loads the declared module (called from loaded module loader)
    /// by resolving the directory structure
    ///
    /// This is the method responsible for resolving the path(s) of the
    /// declared module(s) and mod.rpl file if present.
    /// This method is called when we encounter a declare module (like mod math)
    ///
    fn load_declared_module(
        &mut self,
        parent_directory: &Path,
        name: RawName,
        parent: Option<ModuleId>,
        visibility: Visibility,
        declaration_span: Span,
    ) -> Result<ModuleId> {
        let flat_path = parent_directory.join(format!("{}.{FILE_EXTENSION}", name.node));
        let module_directory = parent_directory.join(&name.node);
        let directory_path = module_directory.join(MOD_FILE);

        let flat_result = self.provider.load(&flat_path);
        let directory_result = self.provider.load(&directory_path);

        // If we had gotten lets say `math` (above method consumes the mod from mod math
        // and calls this)
        // We have tried both math.rpl and math/mod.rpl,
        // so check which one is actually present, use it if only one is;
        // if both are there, that's an ambiguity, so we gotta throw an error.
        let loaded = match (flat_result, directory_result) {
            (Ok(_), Ok(_)) => {
                return Err(FrontendError::ModuleLoad(ModuleLoadError::Ambiguous {
                    module_name: name.node,
                    flat_path,
                    directory_path,
                    span: declaration_span,
                }));
            }
            (Ok(loaded), Err(error)) if error.kind == SourceLoadErrorKind::NotFound => loaded,
            (Err(error), Ok(loaded)) if error.kind == SourceLoadErrorKind::NotFound => loaded,
            (Err(flat_error), Err(directory_error))
                if flat_error.kind == SourceLoadErrorKind::NotFound
                    && directory_error.kind == SourceLoadErrorKind::NotFound =>
            {
                return Err(FrontendError::ModuleLoad(ModuleLoadError::NotFound {
                    module_name: name.node,
                    flat_path,
                    directory_path,
                    span: declaration_span,
                }));
            }
            (Err(flat_error), Err(directory_error))
                if flat_error.kind == SourceLoadErrorKind::NotFound
                    && directory_error.kind != SourceLoadErrorKind::NotFound =>
            {
                return Err(FrontendError::ModuleLoad(ModuleLoadError::Source {
                    requested_path: directory_path,
                    message: directory_error.message,
                    span: Some(declaration_span),
                }));
            }
            (Err(error), _) => {
                return Err(FrontendError::ModuleLoad(ModuleLoadError::Source {
                    requested_path: flat_path,
                    message: error.message,
                    span: Some(declaration_span),
                }));
            }
            (_, Err(error)) => {
                return Err(FrontendError::ModuleLoad(ModuleLoadError::Source {
                    requested_path: directory_path,
                    message: error.message,
                    span: Some(declaration_span),
                }));
            }
        };

        // Both layouts give this module the same directory for its own children.
        //
        // We have resolved the path and loaded the text, so call it again to get
        // the resolved module
        self.load_loaded_module(
            &loaded,
            &module_directory,
            parent,
            Some(name),
            Some(visibility),
            Some(declaration_span),
        )
    }
}
