use facet_json::RawJson;

pub(super) const EVENTS: RawJson<'static> = RawJson::new(
    r#"{
  "events":[{
    "name":"dot_job.queued",
    "description":"A job was submitted to the dedicated Dot test queue.",
    "delivery":["webhook"],
    "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
    "payloadSchema":{
      "type":"object",
      "properties":{"job_id":{"type":"string","format":"uuid"}},
      "required":["job_id"],
      "additionalProperties":false
    }
  }]
}"#,
);

pub(super) const TOOLS: RawJson<'static> = RawJson::new(
    r#"{
  "tools":[
    {
      "name":"list_queued_jobs",
      "description":"List the queued job IDs in the dedicated Dot test queue.",
      "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
      "annotations":{"readOnlyHint":true}
    },
    {
      "name":"claim_job",
      "description":"Claim one queued job and return its prompt and claim ID.",
      "inputSchema":{
        "type":"object",
        "properties":{"job_id":{"type":"string","format":"uuid"}},
        "required":["job_id"],
        "additionalProperties":false
      },
      "annotations":{"readOnlyHint":false,"destructiveHint":false}
    },
    {
      "name":"complete_job",
      "description":"Save the reply for the same job and claim ID.",
      "inputSchema":{
        "type":"object",
        "properties":{
          "job_id":{"type":"string","format":"uuid"},
          "claim_id":{"type":"string","format":"uuid"},
          "reply":{"type":"string"}
        },
        "required":["job_id","claim_id","reply"],
        "additionalProperties":false
      },
      "annotations":{"readOnlyHint":false,"destructiveHint":false}
    }
  ]
}"#,
);
