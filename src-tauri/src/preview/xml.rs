//! A small element tree for Office parts, which are far easier to read as a tree
//! than as a stream. Size is limited by the caller, depth here.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Deeper than any real document; keeps recursion (also in `Drop`) safe.
const MAX_DEPTH: usize = 160;

#[derive(Default, Debug)]
pub struct Node {
    pub name: Box<str>,
    attrs: Vec<(Box<str>, Box<str>)>,
    pub kids: Vec<Node>,
    pub text: String,
}

impl Node {
    fn open(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Self {
        let mut node = Node {
            name: String::from_utf8_lossy(e.local_name().as_ref()).into(),
            ..Default::default()
        };
        for attr in e.attributes().flatten() {
            let key = String::from_utf8_lossy(attr.key.as_ref());
            if key.contains("rsid") || key.starts_with("xmlns") {
                continue;
            }
            if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                node.attrs.push((key.as_ref().into(), v.as_ref().into()));
            }
        }
        node
    }

    /// The returned node is a nameless one around the document element.
    pub fn parse(xml: &[u8]) -> Result<Node, String> {
        let xml = std::str::from_utf8(xml).map_err(|e| e.to_string())?;
        let mut reader = Reader::from_str(xml);
        let mut buf = Vec::new();
        let mut outer: Vec<Node> = Vec::new();
        let mut top = Node::default();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    if outer.len() >= MAX_DEPTH {
                        return Err("XML nested too deeply".into());
                    }
                    outer.push(std::mem::replace(&mut top, Node::open(e, &reader)));
                }
                Ok(Event::Empty(ref e)) => top.kids.push(Node::open(e, &reader)),
                Ok(Event::Text(ref e)) => {
                    if matches!(&*top.name, "t" | "instrText" | "v" | "f" | "tableStyleId") {
                        let text = e.xml_content().map_err(|e| e.to_string())?;
                        top.text.push_str(&text);
                    }
                }
                Ok(Event::GeneralRef(ref e)) => super::append_ref(&mut top.text, e),
                Ok(Event::End(_)) => {
                    if let Some(parent) = outer.pop() {
                        let done = std::mem::replace(&mut top, parent);
                        top.kids.push(done);
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(e.to_string()),
                _ => {}
            }
            buf.clear();
        }
        // A file cut short still shows what it has.
        while let Some(parent) = outer.pop() {
            let done = std::mem::replace(&mut top, parent);
            top.kids.push(done);
        }
        Ok(top)
    }

    /// An attribute by its name without the prefix.
    pub fn attr(&self, local: &str) -> Option<&str> {
        let found = self
            .attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(local))?;
        Some(&found.1)
    }

    /// The relationship an element points to (`r:id` must not match `w:id`).
    pub fn rel(&self) -> Option<&str> {
        let keys = ["r:embed", "r:id", "r:link", "o:relid"];
        let found = self.attrs.iter().find(|(k, _)| keys.contains(&&**k))?;
        Some(&found.1)
    }

    pub fn num(&self, local: &str) -> Option<f32> {
        let n: f32 = self.attr(local)?.trim().parse().ok()?;
        n.is_finite().then_some(n)
    }

    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| &*k.name == name)
    }

    pub fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |n, name| n.kid(name))
    }

    /// `<child val="…">`, the usual shape of a property.
    pub fn val(&self, child: &str) -> Option<&str> {
        self.kid(child)?.attr("val")
    }

    /// An on/off property: present means on unless it says otherwise.
    pub fn on(&self, child: &str) -> Option<bool> {
        let v = self.kid(child)?.attr("val").unwrap_or("1");
        let off = ["0", "false", "off", "none"];
        Some(!off.iter().any(|o| v.eq_ignore_ascii_case(o)))
    }

    /// First descendant with this name, depth first.
    pub fn find(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find_map(|k| {
            if &*k.name == name {
                Some(k)
            } else {
                k.find(name)
            }
        })
    }

    /// Every descendant with this name, not looking inside `skip`.
    pub fn all<'a>(&'a self, name: &str, skip: &str, out: &mut Vec<&'a Node>) {
        for k in &self.kids {
            if &*k.name == name {
                out.push(k);
            } else if &*k.name != skip {
                k.all(name, skip, out);
            }
        }
    }
}
