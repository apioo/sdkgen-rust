use reqwest::multipart::{Form, Part};

#[derive(Clone, Debug, Default)]
pub struct Multipart {
    files: Vec<(String, String, Vec<u8>)>,
    fields: Vec<(String, String)>,
}

impl Multipart {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_file(&mut self, name: impl Into<String>, file_name: impl Into<String>, content: impl Into<Vec<u8>>) {
        self.files.push((name.into(), file_name.into(), content.into()));
    }

    pub fn add_field(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.fields.push((name.into(), value.into()));
    }

    pub fn into_form(self) -> Form {
        let mut form = Form::new();
        for (name, file_name, content) in self.files {
            form = form.part(name, Part::bytes(content).file_name(file_name));
        }

        for (name, value) in self.fields {
            form = form.text(name, value);
        }

        form
    }
}
