use super::super::request_types::CONTENT_TYPE;
use super::super::request_utils::url_encode;
use super::*;

/// Whether `method` carries a request body.
pub(super) fn sends_body(method: &HttpMethod) -> bool {
    matches!(
        method,
        HttpMethod::Post | HttpMethod::Put | HttpMethod::Patch | HttpMethod::Custom(_)
    )
}

/// A file form row with a file picked; a row without one sends nothing.
fn picked_file(field: &FormField) -> Option<&std::path::PathBuf> {
    (field.field_type == FormFieldType::File)
        .then_some(field.file_path.as_ref())
        .flatten()
}

impl RequestPanel {
    /// Add the body type's Content-Type for a text body unless the user set
    /// one. Multipart is left alone: reqwest adds it with the boundary.
    pub(super) fn add_body_content_type(
        &self,
        headers: &mut Vec<(String, String)>,
        body: &ExecutionBody,
    ) {
        if let (ExecutionBody::Text(_), Some(content_type)) = (body, self.body_type.content_type())
        {
            add_default_header(headers, CONTENT_TYPE, content_type);
        }
    }

    /// Whether the form body has an enabled file row with a file picked,
    /// which makes it multipart.
    pub(super) fn has_form_files(&self) -> bool {
        self.body_type == BodyType::Form
            && self
                .form_data
                .iter()
                .any(|f| f.enabled && picked_file(f).is_some())
    }

    /// The enabled text rows of the form, url encoded after `substitute`.
    pub(super) fn urlencoded_form<F>(&self, substitute: &F) -> String
    where
        F: Fn(&str) -> String,
    {
        self.form_data
            .iter()
            .filter(|f| f.is_sent() && f.field_type != FormFieldType::File)
            .map(|f| {
                let key = url_encode(&substitute(&f.key));
                format!("{key}={}", url_encode(&substitute(&f.value)))
            })
            .collect::<Vec<_>>()
            .join("&")
    }

    fn multipart_form<F>(&self, substitute: &F) -> Vec<FormPart>
    where
        F: Fn(&str) -> String,
    {
        self.form_data
            .iter()
            .filter(|f| f.is_sent())
            .filter_map(|f| {
                let value = match f.field_type {
                    FormFieldType::Text => FormPartValue::Text(substitute(&f.value)),
                    FormFieldType::File => FormPartValue::File(picked_file(f)?.clone()),
                };
                Some(FormPart {
                    name: substitute(&f.key),
                    value,
                })
            })
            .collect()
    }

    /// The body to send. A binary file is not read here: the send reads it
    /// off the UI thread (see `execution_http.rs`), so this returns no body
    /// for it. GraphQL sends its query through `ExecutionMode`, so it has no
    /// body here either.
    pub(super) fn build_execution_body<F>(
        &self,
        method: &HttpMethod,
        body_content: &str,
        substitute: &F,
    ) -> ExecutionBody
    where
        F: Fn(&str) -> String,
    {
        if self.request_mode == RequestMode::GraphQL || !sends_body(method) {
            return ExecutionBody::None;
        }
        match self.body_type {
            BodyType::Form if self.has_form_files() => {
                ExecutionBody::Multipart(self.multipart_form(substitute))
            }
            BodyType::Form => {
                let encoded = self.urlencoded_form(substitute);
                if encoded.is_empty() {
                    ExecutionBody::None
                } else {
                    ExecutionBody::Text(encoded)
                }
            }
            BodyType::Binary => ExecutionBody::None,
            _ => ExecutionBody::Text(substitute(body_content)),
        }
    }
}
