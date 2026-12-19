use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct AcceptedWake {
    pub(super) job_id: String,
}
