use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};

/// An event to track, such as `$completed_onboarding`. Events trigger automations.
///
/// ```
/// use bento_laravel::Event;
/// use serde_json::json;
///
/// let event = Event::new("$completed_onboarding", "user@example.com")
///     .field("first_name", "John")
///     .details(json!({ "step": "final" }));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    #[serde(rename = "type")]
    kind: String,
    email: String,
    #[serde(skip_serializing_if = "Map::is_empty")]
    fields: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Value>,
}

impl Event {
    /// An event of this type for the subscriber with this email.
    pub fn new(kind: impl Into<String>, email: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            email: email.into(),
            fields: Map::new(),
            details: None,
        }
    }

    /// Sets a custom field on the subscriber.
    #[must_use]
    pub fn field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }

    /// Sets the event's details, a JSON object such as a purchase's cart.
    #[must_use]
    pub fn details(mut self, details: impl Into<Value>) -> Self {
        self.details = Some(details.into());
        self
    }
}

/// A subscriber to import: created when new, updated otherwise. Imports don't trigger
/// automations.
///
/// ```
/// use bento_laravel::Subscriber;
///
/// let subscriber = Subscriber::new("user@example.com")
///     .first_name("John")
///     .tag("lead")
///     .remove_tag("customers")
///     .field("role", "ceo");
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Subscriber {
    email: String,
    first_name: Option<String>,
    last_name: Option<String>,
    tags: Vec<String>,
    remove_tags: Vec<String>,
    fields: Map<String, Value>,
}

impl Subscriber {
    /// A subscriber with this email.
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            first_name: None,
            last_name: None,
            tags: Vec::new(),
            remove_tags: Vec::new(),
            fields: Map::new(),
        }
    }

    /// Sets the first name.
    #[must_use]
    pub fn first_name(mut self, name: impl Into<String>) -> Self {
        self.first_name = Some(name.into());
        self
    }

    /// Sets the last name.
    #[must_use]
    pub fn last_name(mut self, name: impl Into<String>) -> Self {
        self.last_name = Some(name.into());
        self
    }

    /// Adds a tag.
    #[must_use]
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Removes a tag.
    #[must_use]
    pub fn remove_tag(mut self, tag: impl Into<String>) -> Self {
        self.remove_tags.push(tag.into());
        self
    }

    /// Sets a custom field.
    #[must_use]
    pub fn field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }
}

impl Serialize for Subscriber {
    /// The import format: tags as comma-separated strings, and custom fields beside the email.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in &self.fields {
            map.serialize_entry(key, value)?;
        }
        map.serialize_entry("email", &self.email)?;
        if let Some(name) = &self.first_name {
            map.serialize_entry("first_name", name)?;
        }
        if let Some(name) = &self.last_name {
            map.serialize_entry("last_name", name)?;
        }
        if !self.tags.is_empty() {
            map.serialize_entry("tags", &self.tags.join(","))?;
        }
        if !self.remove_tags.is_empty() {
            map.serialize_entry("remove_tags", &self.remove_tags.join(","))?;
        }
        map.end()
    }
}

/// What a [`CommandData`] does to a subscriber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Command {
    /// Adds a tag.
    AddTag,
    /// Adds a tag through an event, which triggers automations.
    AddTagViaEvent,
    /// Removes a tag.
    RemoveTag,
    /// Sets a field. The query is `{ "key": ..., "value": ... }`.
    AddField,
    /// Removes a field.
    RemoveField,
    /// Subscribes the subscriber.
    Subscribe,
    /// Unsubscribes the subscriber.
    Unsubscribe,
    /// Changes the subscriber's email to the query.
    ChangeEmail,
}

/// A command that changes one subscriber's data.
///
/// ```
/// use bento_laravel::{Command, CommandData};
///
/// let command = CommandData::new(Command::RemoveTag, "user@example.com", "trial");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandData {
    command: Command,
    email: String,
    query: Value,
}

impl CommandData {
    /// A command for the subscriber with this email. The query is the tag, the field, or the new
    /// email, depending on the command.
    pub fn new(command: Command, email: impl Into<String>, query: impl Into<Value>) -> Self {
        Self {
            command,
            email: email.into(),
            query: query.into(),
        }
    }
}

/// How a [`Broadcast`]'s content is formatted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BroadcastType {
    /// Plain content, which Bento wraps in your layout.
    #[default]
    Plain,
    /// Raw HTML, sent as written.
    Raw,
}

/// A broadcast to create.
///
/// ```
/// use bento_laravel::{Broadcast, BroadcastType};
///
/// let broadcast = Broadcast::new("Campaign #1", "Hello world", "<p>Hi {{ visitor.first_name }}</p>")
///     .kind(BroadcastType::Plain)
///     .from("example@example.com", Some("John Doe"))
///     .inclusive_tags("lead,mql")
///     .batch_size_per_hour(1500);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Broadcast {
    name: String,
    subject: String,
    content: String,
    #[serde(rename = "type")]
    kind: BroadcastType,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inclusive_tags: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exclusive_tags: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    segment_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    batch_size_per_hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    send_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    approved: Option<bool>,
}

impl Broadcast {
    /// A broadcast with this name, subject, and content.
    pub fn new(
        name: impl Into<String>,
        subject: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            subject: subject.into(),
            content: content.into(),
            kind: BroadcastType::default(),
            from: None,
            inclusive_tags: None,
            exclusive_tags: None,
            segment_id: None,
            batch_size_per_hour: None,
            send_at: None,
            approved: None,
        }
    }

    /// Sets the content format.
    #[must_use]
    pub fn kind(mut self, kind: BroadcastType) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the sender, who must be an author on your site.
    #[must_use]
    pub fn from(mut self, email: impl Into<String>, name: Option<&str>) -> Self {
        let mut from = Map::new();
        from.insert("email".into(), email.into().into());
        if let Some(name) = name {
            from.insert("name".into(), name.into());
        }
        self.from = Some(from.into());
        self
    }

    /// Sends to subscribers with any of these comma-separated tags.
    #[must_use]
    pub fn inclusive_tags(mut self, tags: impl Into<String>) -> Self {
        self.inclusive_tags = Some(tags.into());
        self
    }

    /// Skips subscribers with any of these comma-separated tags.
    #[must_use]
    pub fn exclusive_tags(mut self, tags: impl Into<String>) -> Self {
        self.exclusive_tags = Some(tags.into());
        self
    }

    /// Sends to this segment.
    #[must_use]
    pub fn segment_id(mut self, id: impl Into<String>) -> Self {
        self.segment_id = Some(id.into());
        self
    }

    /// Sends at most this many emails an hour.
    #[must_use]
    pub fn batch_size_per_hour(mut self, size: u32) -> Self {
        self.batch_size_per_hour = Some(size);
        self
    }

    /// Schedules the broadcast for this ISO 8601 time.
    #[must_use]
    pub fn send_at(mut self, time: impl Into<String>) -> Self {
        self.send_at = Some(time.into());
        self
    }

    /// Marks the broadcast as approved to send.
    #[must_use]
    pub fn approved(mut self, approved: bool) -> Self {
        self.approved = Some(approved);
        self
    }
}

/// An email address to validate, with what else you know about the person.
///
/// ```
/// use bento_laravel::ValidateEmail;
///
/// let check = ValidateEmail::new("user@example.com").name("John Snow").ip("1.1.1.1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidateEmail {
    email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ip: Option<String>,
}

impl ValidateEmail {
    /// Validates this address.
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            name: None,
            user_agent: None,
            ip: None,
        }
    }

    /// Sets the person's full name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the browser's user agent.
    #[must_use]
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Sets the person's IP address.
    #[must_use]
    pub fn ip(mut self, ip: impl Into<String>) -> Self {
        self.ip = Some(ip.into());
        self
    }
}

/// An email template to add to a sequence.
///
/// ```
/// use bento_laravel::SequenceEmail;
///
/// let email = SequenceEmail::new("Day 1: Welcome!", "<p>Thanks for signing up</p>").delay("days", 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SequenceEmail {
    subject: String,
    html: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    inbox_snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delay_interval: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delay_interval_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    editor_choice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bcc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<String>,
}

impl SequenceEmail {
    /// An email with this subject and HTML.
    pub fn new(subject: impl Into<String>, html: impl Into<String>) -> Self {
        Self {
            subject: subject.into(),
            html: html.into(),
            inbox_snippet: None,
            delay_interval: None,
            delay_interval_count: None,
            editor_choice: None,
            cc: None,
            bcc: None,
            to: None,
        }
    }

    /// Sets the preview text shown in the inbox.
    #[must_use]
    pub fn inbox_snippet(mut self, snippet: impl Into<String>) -> Self {
        self.inbox_snippet = Some(snippet.into());
        self
    }

    /// Waits this long after the previous step, such as `("days", 1)`.
    #[must_use]
    pub fn delay(mut self, interval: impl Into<String>, count: u32) -> Self {
        self.delay_interval = Some(interval.into());
        self.delay_interval_count = Some(count);
        self
    }

    /// Sets the editor the template opens in.
    #[must_use]
    pub fn editor_choice(mut self, editor: impl Into<String>) -> Self {
        self.editor_choice = Some(editor.into());
        self
    }

    /// Sets the CC address.
    #[must_use]
    pub fn cc(mut self, cc: impl Into<String>) -> Self {
        self.cc = Some(cc.into());
        self
    }

    /// Sets the BCC address.
    #[must_use]
    pub fn bcc(mut self, bcc: impl Into<String>) -> Self {
        self.bcc = Some(bcc.into());
        self
    }

    /// Sets the To address, in place of the subscriber's.
    #[must_use]
    pub fn to(mut self, to: impl Into<String>) -> Self {
        self.to = Some(to.into());
        self
    }
}
