//! Provide source text to the frontend from supported host-side sources.

mod provider;

pub(crate) use provider::FileSystemSource;
#[cfg(test)]
pub(crate) use provider::InMemorySource;
