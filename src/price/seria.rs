use std::{
    fs::{self, OpenOptions},
    io::Write,
    ops::Range,
    path::Path,
};

const LIBRARY: &str = "Libraries/OL.seria";

#[derive(Default)]
struct Record {
    stats: bool,
    target: bool,
    oid_fields: usize,
    price: Option<Range<usize>>,
    duplicate_price: bool,
}

enum PriceField {
    Existing(Range<usize>),
    Omitted { position: usize, crlf: bool },
}

fn locate_price(file: &[u8], oid: &[u8]) -> Result<PriceField, &'static str> {
    let mut depth = 0usize;
    let mut root_count = 0;
    let mut library_root = false;
    let mut record = Record::default();
    let mut price = None;
    let mut offset = 0;
    for raw in file.split_inclusive(|byte| *byte == b'\n') {
        let start = offset;
        offset += raw.len();
        let line = raw.strip_suffix(b"\n").unwrap_or(raw);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        match line {
            b"{" => {
                if depth == 0 {
                    root_count += 1;
                } else if depth == 1 {
                    record = Record::default();
                }
                depth += 1;
            }
            b"}" => {
                if depth == 2 && record.stats && record.target {
                    if price.is_some() || record.oid_fields != 1 || record.duplicate_price {
                        return Err("duplicate price or part record in OL.seria");
                    }
                    price = Some(match record.price.take() {
                        Some(value) => PriceField::Existing(value),
                        None => PriceField::Omitted {
                            position: start,
                            crlf: raw.ends_with(b"\r\n"),
                        },
                    });
                }
                depth = depth.checked_sub(1).ok_or("unbalanced OL.seria")?;
            }
            b"m_classname=ObjectsLibrary" if depth == 1 => library_root = true,
            b"m_classname=Stats" if depth == 2 => record.stats = true,
            _ if depth == 2 => {
                if let Some(value) = line.strip_prefix(b"m_oid=") {
                    record.oid_fields += 1;
                    record.target |= value == oid;
                } else if let Some(value) = line.strip_prefix(b"m_price=") {
                    record.duplicate_price |= record.price.is_some();
                    record.price = Some(start + line.len() - value.len()..start + line.len());
                }
            }
            _ => {}
        }
    }
    if depth != 0 || root_count != 1 || !library_root {
        return Err("invalid ObjectsLibrary root");
    }
    price.ok_or("part type not found in OL.seria")
}

pub fn save_price(oid: &[u8], expected: i32, new_price: i32) -> Result<(), String> {
    let mut file = fs::read(LIBRARY).map_err(|error| format!("{LIBRARY}: {error}"))?;
    let price = locate_price(&file, oid)?;
    let original = match &price {
        PriceField::Existing(range) => std::str::from_utf8(&file[range.clone()])
            .ok()
            .and_then(|text| text.trim().parse::<i32>().ok())
            .ok_or("invalid price in OL.seria")?,
        PriceField::Omitted { .. } => 0,
    };
    if original != expected {
        return Err(
            "disk price differs from the loaded price; restart HighFleet before editing".into(),
        );
    }

    let temp = format!("{LIBRARY}.hf_ext_edit_{}.tmp", std::process::id());
    let temp = Path::new(&temp);
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|error| format!("could not stage OL.seria: {error}"))?;
    let staged = (|| {
        let new_price = new_price.to_string();
        match price {
            PriceField::Existing(range) => {
                output.write_all(&file[..range.start])?;
                output.write_all(new_price.as_bytes())?;
                output.write_all(&file[range.end..])?;
            }
            PriceField::Omitted { position, crlf } => {
                output.write_all(&file[..position])?;
                output.write_all(b"m_price=")?;
                output.write_all(new_price.as_bytes())?;
                output.write_all(if crlf { b"\r\n" } else { b"\n" })?;
                output.write_all(&file[position..])?;
            }
        }
        output.sync_all()
    })();
    drop(output);
    let result = staged
        .map_err(|error| format!("could not write staged OL.seria: {error}"))
        .and_then(|()| {
            let current = fs::read(LIBRARY).map_err(|error| format!("{LIBRARY}: {error}"))?;
            if current != file {
                return Err("OL.seria changed while the edit was being saved".into());
            }
            file.clear();
            fs::rename(temp, LIBRARY)
                .map_err(|error| format!("could not replace OL.seria: {error}"))
        });
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
