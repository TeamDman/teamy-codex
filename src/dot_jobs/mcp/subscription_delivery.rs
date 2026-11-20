use facet::Facet;

#[derive(Facet)]
pub(super) struct SubscriptionDelivery<'a> {
    pub mode: &'a str,
    pub url: &'a str,
    pub secret: Option<&'a str>,
}
