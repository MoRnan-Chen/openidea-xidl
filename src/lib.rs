//! OpenIDEA plugin: XIDL language support.
//!
//! `XidlPlugin` is the single integration point with the OpenIDEA host. The
//! language implementation is split into small modules:
//!
//! - [`lexer`] / [`text`]: tokenization and token text helpers (UTF-8 byte ranges)
//! - [`schema`]: schema declaration collection and the `xidl#schema#<name>` key
//! - [`highlight`]: context-aware classification and highlight tokens
//! - [`outline`] / [`folding`]: structure outline and brace folding
//! - [`index`]: document indexer edges (definitions / references)
//! - [`include`]: `include { "..." }` parsing and path resolution
//! - [`project_files`]: the only module that calls the OpenIDEA host
//! - [`navigation`] / [`links`]: definition targets and document links
//! - [`completion`]: completion for annotations, keywords, types, middleware
//!   names and `include` paths

mod completion;
mod folding;
mod highlight;
mod include;
mod index;
mod lexer;
mod links;
mod navigation;
mod outline;
mod project_files;
mod schema;
mod text;

use openidea_plugin::indexing::{Document as IndexDocument, DocumentIndexer, Edges};
use openidea_plugin::language_features::{DocumentLink, LanguageFeatures};
use openidea_plugin::providers::{CompletionItem, Document as ProviderDocument, Providers};
use openidea_plugin::syntax::{Fold, Symbol, SyntaxProvider, Token};
use openidea_plugin::{Error, Invocation, Location, Plugin, Position, register_plugin};

/// The OpenIDEA plugin type. One instance lives for the plugin's Wasm instance.
#[derive(Default)]
pub struct XidlPlugin;

impl Plugin for XidlPlugin {
    fn run_command(
        &mut self,
        id: &str,
        _ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        Err(Error::NotFound(format!("command {id}")))
    }
}

impl SyntaxProvider for XidlPlugin {
    fn highlights(&mut self, _language: &str, text: &str) -> Vec<Token> {
        highlight::highlights(text)
    }

    fn outline(&mut self, _language: &str, text: &str) -> Vec<Symbol> {
        outline::outline(text)
    }

    fn folding(&mut self, _language: &str, text: &str) -> Vec<Fold> {
        folding::folding(text)
    }
}

impl Providers for XidlPlugin {
    fn completion(
        &mut self,
        doc: &ProviderDocument,
        at: Position,
        trigger: Option<&str>,
    ) -> Vec<CompletionItem> {
        let project = project_files::HostProjectFiles::for_document(&doc.path);
        completion::completions(doc, at, trigger, &project)
    }

    fn definition(&mut self, doc: &ProviderDocument, at: Position) -> Vec<Location> {
        navigation::definition_locations(doc, at)
    }
}

impl DocumentIndexer for XidlPlugin {
    fn index(&mut self, doc: &IndexDocument) -> Edges {
        index::index_document(doc)
    }
}

impl LanguageFeatures for XidlPlugin {
    fn document_links(&mut self, doc: &ProviderDocument) -> Vec<DocumentLink> {
        links::document_links(doc)
    }
}

register_plugin!(XidlPlugin, syntax, providers, indexing, language_features);
