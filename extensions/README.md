# Optional extensions for Plutos

| Extension | What it adds | Requirements |
| --- | --- | --- |
| [Context 1.2.3](../plugins/plutos-context/) | Scoped recall and handoff guidance for new conversations and delegated work | A compatible agent host |
| [Research](research/) | Local evidence search, source comparison and opt-in public retrieval | Standalone Rust executable for Windows or Linux x64 |

Install either independently. Context is a host skill. Research calls the trusted core executable directly when PLUTOS_CONTEXT_BIN is set. Installing a skill alone does not configure a server. Neither component modifies the core executable, starts a daemon or grants access to chats. The public build excludes personal records, credentials and workstation-specific integrations.
