//! The operations the record lists (`docs/design/printing.md`, Decision 1) as typed calls. Each
//! takes validated types, so no unchecked string reaches a URI, and returns sanitized values.

use crate::{
    client::{Client, outgoing_name},
    codes::operation,
    error::Error,
    limits::{MAX_DOCUMENT_BYTES, MAX_JOBS, MAX_PRINTERS, MAX_VALUES_PER_ATTRIBUTE},
    model::{JOB_ATTRIBUTES, Job, PRINTER_ATTRIBUTES, Printer},
    types::{JobId, MimeType, PrinterName},
    wire::{Attribute, Group, GroupKind, Message, StringKind},
};

const JOBS_RESOURCE: &str = "/jobs/";

/// Which jobs `Get-Jobs` lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhichJobs {
    NotCompleted,
    Completed,
    All,
}

impl WhichJobs {
    fn keyword(self) -> &'static str {
        match self {
            Self::NotCompleted => "not-completed",
            Self::Completed => "completed",
            Self::All => "all",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobsQuery {
    /// One queue, or all of them.
    pub printer: Option<PrinterName>,
    pub which: WhichJobs,
    /// Only the jobs of the user the client acts as (`my-jobs`).
    pub mine_only: bool,
    /// At most this many jobs, and never more than the limit of the crate.
    pub limit: usize,
    /// Where a page starts, to read a long queue in pieces.
    pub first_job_id: Option<JobId>,
}

impl Default for JobsQuery {
    fn default() -> Self {
        Self {
            printer: None,
            which: WhichJobs::NotCompleted,
            mine_only: true,
            limit: MAX_JOBS,
            first_job_id: None,
        }
    }
}

fn printer_uri(name: &PrinterName) -> String {
    format!("ipp://localhost/printers/{name}")
}

fn printer_resource(name: &PrinterName) -> String {
    format!("/printers/{name}")
}

fn uri_attribute(name: &str, uri: &str) -> Attribute {
    Attribute::string(name, StringKind::Uri, uri)
}

fn count(n: usize, most: usize) -> i32 {
    i32::try_from(n.clamp(1, most)).unwrap_or(1)
}

fn printer_groups(answer: &Message) -> Vec<Printer> {
    answer
        .groups_of(GroupKind::Printer)
        .filter_map(Printer::from_group)
        .take(MAX_PRINTERS)
        .collect()
}

fn job_groups(answer: &Message) -> impl Iterator<Item = Job> + '_ {
    answer.groups_of(GroupKind::Job).filter_map(Job::from_group)
}

impl Client {
    /// `CUPS-Get-Printers`.
    pub fn get_printers(&self) -> Result<Vec<Printer>, Error> {
        self.list_destinations(operation::CUPS_GET_PRINTERS)
    }

    /// `CUPS-Get-Classes`.
    pub fn get_classes(&self) -> Result<Vec<Printer>, Error> {
        self.list_destinations(operation::CUPS_GET_CLASSES)
    }

    fn list_destinations(&self, operation: u16) -> Result<Vec<Printer>, Error> {
        let attributes = vec![
            Attribute::integer("limit", i32::try_from(MAX_PRINTERS).unwrap_or(i32::MAX)),
            Attribute::keywords("requested-attributes", &PRINTER_ATTRIBUTES),
        ];
        Ok(printer_groups(&self.call(
            "/",
            operation,
            attributes,
            Vec::new(),
        )?))
    }

    /// `CUPS-Get-Default`: the default destination of the system, or `Err` when there is none.
    pub fn get_default(&self) -> Result<Printer, Error> {
        let attributes = vec![Attribute::keywords(
            "requested-attributes",
            &PRINTER_ATTRIBUTES,
        )];
        let answer = self.call("/", operation::CUPS_GET_DEFAULT, attributes, Vec::new())?;
        printer_groups(&answer)
            .into_iter()
            .next()
            .ok_or(Error::Malformed("printer"))
    }

    /// `Get-Printer-Attributes` for the attributes of [`Printer`].
    pub fn get_printer(&self, name: &PrinterName) -> Result<Printer, Error> {
        let answer = self.printer_answer(name, &PRINTER_ATTRIBUTES)?;
        printer_groups(&answer)
            .into_iter()
            .next()
            .ok_or(Error::Malformed("printer"))
    }

    /// `Get-Printer-Attributes` for attributes chosen by the caller, as the printer sent them
    /// (still untrusted: texts must go through [`crate::sanitize`]).
    pub fn printer_attributes(
        &self,
        name: &PrinterName,
        requested: &[&str],
    ) -> Result<Vec<Attribute>, Error> {
        if requested.is_empty() || requested.len() > MAX_VALUES_PER_ATTRIBUTE {
            return Err(Error::Invalid("requested attributes"));
        }
        let answer = self.printer_answer(name, requested)?;
        let group = answer
            .groups_of(GroupKind::Printer)
            .next()
            .ok_or(Error::Malformed("printer"))?;
        Ok(group.attributes.clone())
    }

    fn printer_answer(&self, name: &PrinterName, requested: &[&str]) -> Result<Message, Error> {
        let attributes = vec![
            uri_attribute("printer-uri", &printer_uri(name)),
            Attribute::keywords("requested-attributes", requested),
        ];
        self.call(
            &printer_resource(name),
            operation::GET_PRINTER_ATTRIBUTES,
            attributes,
            Vec::new(),
        )
    }

    /// `Get-Jobs`.
    pub fn get_jobs(&self, query: &JobsQuery) -> Result<Vec<Job>, Error> {
        let (resource, uri) = match &query.printer {
            Some(name) => (printer_resource(name), printer_uri(name)),
            None => ("/".to_owned(), "ipp://localhost/".to_owned()),
        };
        let mut attributes = vec![
            uri_attribute("printer-uri", &uri),
            Attribute::string("requesting-user-name", StringKind::Name, self.user()),
            Attribute::boolean("my-jobs", query.mine_only),
            Attribute::string("which-jobs", StringKind::Keyword, query.which.keyword()),
            Attribute::integer("limit", count(query.limit, MAX_JOBS)),
            Attribute::keywords("requested-attributes", &JOB_ATTRIBUTES),
        ];
        if let Some(first) = query.first_job_id {
            attributes.push(Attribute::integer("first-job-id", first.get()));
        }
        let answer = self.call(&resource, operation::GET_JOBS, attributes, Vec::new())?;
        Ok(job_groups(&answer)
            .take(query.limit.clamp(1, MAX_JOBS))
            .collect())
    }

    /// `Get-Job-Attributes`.
    pub fn get_job(&self, id: JobId) -> Result<Job, Error> {
        let mut attributes = self.job_attributes(id);
        attributes.push(Attribute::keywords("requested-attributes", &JOB_ATTRIBUTES));
        let answer = self.call(
            JOBS_RESOURCE,
            operation::GET_JOB_ATTRIBUTES,
            attributes,
            Vec::new(),
        )?;
        job_groups(&answer).next().ok_or(Error::Malformed("job"))
    }

    /// `Cancel-Job`, for a job the caller owns.
    pub fn cancel_job(&self, id: JobId) -> Result<(), Error> {
        self.job_action(operation::CANCEL_JOB, id)
    }

    /// `Hold-Job`, for a job the caller owns.
    pub fn hold_job(&self, id: JobId) -> Result<(), Error> {
        self.job_action(operation::HOLD_JOB, id)
    }

    /// `Release-Job`, for a job the caller owns.
    pub fn release_job(&self, id: JobId) -> Result<(), Error> {
        self.job_action(operation::RELEASE_JOB, id)
    }

    fn job_action(&self, operation: u16, id: JobId) -> Result<(), Error> {
        self.call(
            JOBS_RESOURCE,
            operation,
            self.job_attributes(id),
            Vec::new(),
        )
        .map(drop)
    }

    pub(crate) fn job_attributes(&self, id: JobId) -> Vec<Attribute> {
        vec![
            uri_attribute("job-uri", &format!("ipp://localhost/jobs/{id}")),
            Attribute::string("requesting-user-name", StringKind::Name, self.user()),
        ]
    }

    /// `Print-Job`: the document is sent as it is, at most 8 MiB.
    pub fn print_job(
        &self,
        printer: &PrinterName,
        document: &[u8],
        format: &MimeType,
        job_name: &str,
    ) -> Result<JobId, Error> {
        if document.is_empty() || document.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::Invalid("document size"));
        }
        let attributes = vec![
            uri_attribute("printer-uri", &printer_uri(printer)),
            Attribute::string("requesting-user-name", StringKind::Name, self.user()),
            Attribute::string("job-name", StringKind::Name, &outgoing_name(job_name)),
            Attribute::string("document-format", StringKind::MimeType, format.as_str()),
        ];
        let answer = self.call(
            &printer_resource(printer),
            operation::PRINT_JOB,
            attributes,
            document.to_vec(),
        )?;
        let id = answer
            .groups_of(GroupKind::Job)
            .find_map(|group: &Group| group.attribute("job-id")?.first()?.as_i32())
            .ok_or(Error::Malformed("job-id"))?;
        JobId::new(id).map_err(|_| Error::Malformed("job-id"))
    }
}
