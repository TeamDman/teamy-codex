use facet::Facet;

#[derive(Facet)]
#[facet(deny_unknown_fields)]
pub(super) struct Empty {}
