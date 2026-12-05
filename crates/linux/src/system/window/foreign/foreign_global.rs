/// One global the compositor advertised on the registry.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Global {
    pub(crate) name: u32,
    pub(crate) interface: String,
    pub(crate) version: u32,
}
