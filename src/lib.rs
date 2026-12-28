//! OpenIDEA plugin: XIDL language support.

mod xidl;

use openidea_plugin::indexing::{Document as IndexDocument, DocumentIndexer, Edges};
use openidea_plugin::language_features::{DocumentLink, LanguageFeatures};
use openidea_plugin::providers::{Document as ProviderDocument, Providers};
use openidea_plugin::syntax::{Fold, Symbol, SyntaxProvider, Token};
use openidea_plugin::{Error, Invocation, Location, Plugin, Position, register_plugin};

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
        xidl::highlights(text)
    }

    fn outline(&mut self, _language: &str, text: &str) -> Vec<Symbol> {
        xidl::outline(text)
    }

    fn folding(&mut self, _language: &str, text: &str) -> Vec<Fold> {
        xidl::folding(text)
    }
}

impl Providers for XidlPlugin {
    fn definition(&mut self, doc: &ProviderDocument, at: Position) -> Vec<Location> {
        xidl::definition_locations(doc, at)
    }
}

impl DocumentIndexer for XidlPlugin {
    fn index(&mut self, doc: &IndexDocument) -> Edges {
        xidl::index_document(doc)
    }
}

impl LanguageFeatures for XidlPlugin {
    fn document_links(&mut self, doc: &ProviderDocument) -> Vec<DocumentLink> {
        xidl::document_links(doc)
    }
}

register_plugin!(XidlPlugin, syntax, providers, indexing, language_features);
