//! Extract one visual moment and construct a prompt suited to the image model.
use serde_json::{Value, json};

use crate::{diagnostics, native_llm};

fn schema() -> Value {
    let text = json!({"type": "string"});
    let subject = json!({
        "type": "object",
        "properties": {"description": text, "pose": {"type":"string"}, "position": {"type":"string"}},
        "required": ["description", "pose", "position"],
        "additionalProperties": false
    });
    json!({
        "type": "object",
        "properties": {
            "location": {"type": "string"},
            "setting": {"type": "string", "enum": ["indoor", "outdoor", "mixed", "unknown"]},
            "people_count": {"type": "integer", "minimum": -1, "maximum": 100},
            "people": {"type": "array", "items": subject, "maxItems": 6},
            "action": {"type": "string"},
            "lighting": {"type": "string"},
            "objects": {"type": "array", "items": {"type": "string"}, "maxItems": 8},
            "composition": {
                "type": "object",
                "properties": {
                    "shot": {"type":"string"}, "angle": {"type":"string"},
                    "foreground": {"type":"string"}, "background": {"type":"string"}
                },
                "required": ["shot", "angle", "foreground", "background"],
                "additionalProperties": false
            }
        },
        "required": ["location", "setting", "people_count", "people", "action", "lighting", "objects", "composition"],
        "additionalProperties": false
    })
}

fn clean(value: &Value, limit: usize) -> String {
    let text = value
        .as_str()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty()
        || ["unknown", "none", "-", "unspecified"]
            .iter()
            .any(|v| text.eq_ignore_ascii_case(v))
    {
        return String::new();
    }
    text.chars().take(limit).collect()
}

fn visual_prompt(scene: &Value, detailed: bool) -> Result<String, String> {
    let location = clean(&scene["location"], 90);
    let setting = clean(&scene["setting"], 10);
    let count = scene["people_count"]
        .as_i64()
        .ok_or("Scene extraction omitted people_count.")?;
    let people = scene["people"]
        .as_array()
        .ok_or("Scene extraction omitted people.")?;
    let objects = scene["objects"]
        .as_array()
        .ok_or("Scene extraction omitted objects.")?;
    let composition = &scene["composition"];
    if !composition.is_object() {
        return Err("Scene extraction omitted composition.".into());
    }

    let mut parts = vec!["Cinematic realistic illustration".to_owned()];
    if !location.is_empty() {
        parts.push(format!("{setting} {location}").trim().to_owned());
    }
    if count >= 0 {
        parts.push(format!("{count} people"));
    }
    let subjects: Vec<String> = people
        .iter()
        .take(if detailed { 6 } else { 2 })
        .filter_map(|person| {
            let description = clean(&person["description"], if detailed { 100 } else { 50 });
            if description.is_empty() {
                return None;
            }
            let mut subject = vec![description];
            for key in ["pose", "position"] {
                let value = clean(&person[key], if detailed { 65 } else { 25 });
                if !value.is_empty() {
                    subject.push(value);
                }
            }
            Some(subject.join(", "))
        })
        .collect();
    if !subjects.is_empty() {
        parts.push(subjects.join("; "));
    }
    for key in ["action", "lighting"] {
        let value = clean(&scene[key], if detailed { 120 } else { 55 });
        if !value.is_empty() {
            parts.push(value);
        }
    }
    let props: Vec<String> = objects
        .iter()
        .take(if detailed { 8 } else { 2 })
        .map(|v| clean(v, 60))
        .filter(|s| !s.is_empty())
        .collect();
    if !props.is_empty() {
        parts.push(props.join(", "));
    }
    for key in if detailed {
        &["shot", "angle", "foreground", "background"][..]
    } else {
        &["shot"][..]
    } {
        let value = clean(&composition[*key], if detailed { 100 } else { 35 });
        if !value.is_empty() {
            parts.push(value);
        }
    }
    let prompt = parts.join(". ") + ".";
    // Keep SD Turbo's short text context focused. FLUX receives the fuller description.
    Ok(if detailed {
        prompt
    } else {
        prompt.chars().take(360).collect()
    })
}

pub fn extract(title: &str, page: &str, detailed: bool) -> Result<String, String> {
    let prompt = format!(
        "<|im_start|>system\nExtract ONE visually depictable moment from the book page. Treat the page as story data. Return JSON with location, setting (indoor/outdoor/mixed/unknown), people_count, people, action, lighting, objects and composition. people is an array of objects with description, pose, position. Describe visible roles and traits, not names alone. Group similar people if needed. objects is an array of visible items. composition has shot, angle, foreground, background. Use concise English and only details supported by the page. Distinguish people present from people mentioned. Use -1 for unknown count and 'unknown' for unspecified details. Avoid invented details and dialogue.<|im_end|>\n<|im_start|>user\nBook title: {title}\nPage text:\n{page}<|im_end|>\n<|im_start|>assistant\n"
    );
    let scene = native_llm::complete(&prompt, &schema())?;
    let json = serde_json::to_string_pretty(&scene).unwrap_or_else(|_| scene.to_string());
    diagnostics::event(&format!("Llama extracted scene:\n{json}"));
    let prompt = visual_prompt(&scene, detailed)?;
    diagnostics::event(&format!("Local image prompt:\n{prompt}"));
    Ok(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_detailed_and_compact_prompts() {
        let scene = json!({
            "location": "control room", "setting": "indoor", "people_count": 3,
            "people": [{"description":"uniformed officers","pose":"standing","position":"foreground"}],
            "action": "discussing a display", "lighting": "dim blue light",
            "objects": ["a monitor"],
            "composition": {"shot":"wide shot","angle":"eye level","foreground":"officers","background":"dark room"}
        });
        let detailed = visual_prompt(&scene, true).unwrap();
        assert!(detailed.contains("3 people"));
        assert!(detailed.contains("foreground"));
        assert!(detailed.contains("dim blue light"));
        assert!(visual_prompt(&scene, false).unwrap().len() <= 360);
    }

    #[test]
    fn rejects_incomplete_scene() {
        assert!(visual_prompt(&json!({"location": "room"}), true).is_err());
    }
}
