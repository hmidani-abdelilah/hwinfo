use serde::Serialize;

use crate::core::model::{DeviceInfo, Sample};

#[derive(Serialize)]
pub struct Report {
    pub app: &'static str,
    pub generated_at: String,
    pub info: DeviceInfo,
    pub sample: Sample,
}

pub fn build_report(info: &DeviceInfo, sample: &Sample) -> Report {
    Report {
        app: "hwinfo",
        generated_at: chrono::Local::now().to_rfc3339(),
        info: info.clone(),
        sample: sample.clone(),
    }
}

pub fn to_json(info: &DeviceInfo, sample: &Sample) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&build_report(info, sample))
}

pub fn to_txt(info: &DeviceInfo, sample: &Sample) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "hwinfo report - generated at {}",
        chrono::Local::now().to_rfc3339()
    );
    let _ = writeln!(out, "{:=<60}", "=");

    for section in &info.sections {
        let _ = writeln!(out, "\n[{}]", section.category.as_str());
        for entry in &section.entries {
            let _ = writeln!(out, "  {:28} {}", entry.label, entry.value);
        }
    }

    let _ = writeln!(out, "\n[Sensors]");
    for sensor in &sample.sensors {
        let _ = writeln!(
            out,
            "  {:32} {:>10.2} {}",
            sensor.name, sensor.value, sensor.unit
        );
    }
    out
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn to_html(info: &DeviceInfo, sample: &Sample) -> String {
    let mut out = String::from(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>hwinfo report</title>\
         <style>body{font-family:system-ui,sans-serif;margin:2rem;color:#1a1a1a}\
         table{border-collapse:collapse;margin-bottom:1.5rem;min-width:40rem}\
         th,td{text-align:left;padding:.3rem .8rem;border-bottom:1px solid #ddd}\
         th{background:#f4f4f4}.sensor td:nth-child(2){font-variant-numeric:tabular-nums}</style>\
         </head><body>",
    );
    out.push_str(&format!(
        "<h1>hwinfo report</h1><p>Generated at {}</p>",
        chrono::Local::now().to_rfc3339()
    ));

    for section in &info.sections {
        out.push_str(&format!(
            "<h2>{}</h2><table>",
            escape_html(section.category.as_str())
        ));
        for entry in &section.entries {
            out.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                escape_html(&entry.label),
                escape_html(&entry.value)
            ));
        }
        out.push_str("</table>");
    }

    out.push_str("<h2>Sensors</h2><table class=\"sensor\">");
    for sensor in &sample.sensors {
        out.push_str(&format!(
            "<tr><td>{}</td><td>{:.2} {}</td></tr>",
            escape_html(&sensor.name),
            sensor.value,
            escape_html(&sensor.unit)
        ));
    }
    out.push_str("</table></body></html>");
    out
}

/// Quotes a field when it contains characters that would break the CSV layout.
fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn to_csv(info: &DeviceInfo, sample: &Sample) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "type,label,value");
    for section in &info.sections {
        for entry in &section.entries {
            let _ = writeln!(
                out,
                "section,{},{},{}",
                section.category.as_str(),
                csv_escape(&entry.label),
                csv_escape(&entry.value)
            );
        }
    }
    for sensor in &sample.sensors {
        let _ = writeln!(
            out,
            "sensor,{},{},{:.2},{}",
            sensor.kind.as_str(),
            csv_escape(&sensor.name),
            sensor.value,
            csv_escape(&sensor.unit)
        );
    }
    out
}

pub fn to_xml(info: &DeviceInfo, sample: &Sample) -> String {
    use std::fmt::Write;
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<report>\n");
    let _ = writeln!(
        out,
        "  <generated_at>{}</generated_at>",
        escape_html(&chrono::Local::now().to_rfc3339())
    );
    let _ = writeln!(
        out,
        "  <info captured_at=\"{}\">",
        escape_html(&info.captured_at)
    );
    for section in &info.sections {
        let _ = writeln!(
            out,
            "    <section category=\"{}\">",
            section.category.as_str()
        );
        for entry in &section.entries {
            let _ = writeln!(
                out,
                "      <entry label=\"{}\" value=\"{}\"/>",
                escape_html(&entry.label),
                escape_html(&entry.value)
            );
        }
        let _ = writeln!(out, "    </section>");
    }
    let _ = writeln!(out, "  </info>");
    let _ = writeln!(out, "  <sample timestamp_ms=\"{}\">", sample.timestamp_ms);
    for sensor in &sample.sensors {
        let _ = writeln!(
            out,
            "    <sensor name=\"{}\" kind=\"{}\" unit=\"{}\" value=\"{:.2}\"/>",
            escape_html(&sensor.name),
            sensor.kind.as_str(),
            escape_html(&sensor.unit),
            sensor.value
        );
    }
    let _ = writeln!(out, "  </sample>");
    out.push_str("</report>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Category, Section, SensorKind, SensorReading};

    fn fixture() -> (DeviceInfo, Sample) {
        let mut sec = Section::new(Category::Cpu);
        sec.push("Name", "Test <CPU> & \"more\"");
        let info = DeviceInfo {
            sections: vec![sec],
            captured_at: "now".into(),
        };
        let sample = Sample {
            timestamp_ms: 0,
            sensors: vec![SensorReading::new("Temp", SensorKind::Temperature, 41.5)],
        };
        (info, sample)
    }

    #[test]
    fn json_is_valid_and_contains_data() {
        let (info, sample) = fixture();
        let json = to_json(&info, &sample).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["info"]["sections"][0]["entries"][0]["label"], "Name");
        assert_eq!(value["sample"]["sensors"][0]["value"], 41.5);
    }

    #[test]
    fn txt_contains_sections_and_sensors() {
        let (info, sample) = fixture();
        let txt = to_txt(&info, &sample);
        assert!(txt.contains("[CPU]"));
        assert!(txt.contains("Temp"));
        assert!(txt.contains("41.50"));
    }

    #[test]
    fn html_escapes_special_chars() {
        let (info, sample) = fixture();
        let html = to_html(&info, &sample);
        assert!(html.contains("Test &lt;CPU&gt; &amp; &quot;more&quot;"));
        assert!(!html.contains("<CPU>"));
        assert!(html.contains("</html>"));
    }

    #[test]
    fn csv_lists_sections_and_sensors() {
        let (info, sample) = fixture();
        let csv = to_csv(&info, &sample);
        assert!(csv.starts_with("type,label,value"));
        assert!(csv.contains("section,CPU,Name,\"Test <CPU> & \"\"more\"\"\""));
        assert!(csv.contains("sensor,Temperature,Temp,41.50,°C"));
    }

    #[test]
    fn csv_quotes_fields_with_special_chars() {
        assert_eq!(csv_escape("plain"), "plain");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn xml_is_wellformed_and_escaped() {
        let (info, sample) = fixture();
        let xml = to_xml(&info, &sample);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("<section category=\"CPU\">"));
        assert!(xml.contains("Test &lt;CPU&gt; &amp; &quot;more&quot;"));
        assert!(!xml.contains("<CPU>"));
        assert!(
            xml.contains(
                "<sensor name=\"Temp\" kind=\"Temperature\" unit=\"°C\" value=\"41.50\"/>"
            )
        );
        assert!(xml.ends_with("</report>\n"));
    }
}
