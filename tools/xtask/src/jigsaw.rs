use crate::families::{Axis, Element, Fade, Family, Input, Location, Pool, PostProcess, Projection, Rule, RuleSet, State};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;

const POST_PROCESS: [PostProcess; 4] = [PostProcess::None, PostProcess::SupportBlock, PostProcess::Beard, PostProcess::All];
const PROJECTION: [Projection; 2] = [Projection::Rigid, Projection::TerrainMatching];
const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
const PACK_PREFIXES: [&str; 2] = ["abandoned_camp/", "trail_ruins/"];
const TRIAL_CHAMBERS_STRUCTURE: &str = "trial_chambers_structure.json";
const FAMILIES: [&str; 4] = ["village", "bastion", "ancient_city", "trial_chambers"];
const NAMESPACE: &str = "minecraft:";
const BLOCK_HASHES: &str = include_str!("../../../data/blocks/block_hashes.json");

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn bare(name: &str) -> &str {
    name.strip_prefix(NAMESPACE).unwrap_or(name)
}

fn real(value: f64) -> f32 {
    (((value as f32 as f64) * 1e7).round() / 1e7) as f32
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a string")
}

fn number(value: &Value) -> u64 {
    value.as_u64().expect("an unsigned number")
}

fn hex(value: &Value) -> u64 {
    u64::from_str_radix(text(value).trim_start_matches("0x"), 16).expect("a hex word")
}

struct Blocks {
    by_hash: HashMap<u32, (String, BTreeMap<String, State>)>,
}

impl Blocks {
    fn load() -> Self {
        let table: BTreeMap<String, (String, BTreeMap<String, State>)> = serde_json::from_str(BLOCK_HASHES).expect("block_hashes.json parses");
        let by_hash = table.into_iter().map(|(hash, block)| (hash.parse().expect("a block hash"), block)).collect();
        Self { by_hash }
    }

    fn get(&self, info: &Value) -> &(String, BTreeMap<String, State>) {
        &self.by_hash[&(number(&info["hash"]) as u32)]
    }

    fn name(&self, info: &Value) -> String {
        bare(&self.get(info).0).to_owned()
    }

    fn result(&self, info: &Value) -> (String, BTreeMap<String, State>) {
        let (name, states) = self.get(info);
        (bare(name).to_owned(), states.clone())
    }
}

fn names_of(blocks: &Blocks, list: &Value) -> Vec<String> {
    let mut names: Vec<String> = list.as_array().expect("block list").iter().map(|block| blocks.name(block)).collect();
    names.sort();
    names
}

fn block_rule(blocks: &Blocks, rule: &Value) -> Rule {
    let source = &rule["source"];
    let probability = |value: &Value| real(value.as_f64().expect("probability"));
    let from = match text(&source["kind"]) {
        "block_match" => Input::Block(bare(text(&source["blocks"][0])).to_owned()),
        "block_match_random" => Input::Chance {
            block: blocks.name(&source["block"]),
            chance: probability(&source["probability"]),
        },
        "true_if_found" => Input::AnyOf {
            blocks: names_of(blocks, &source["blocks"]),
            chance: probability(&source["probability"]),
        },
        other => panic!("unsupported input predicate {other}"),
    };
    let target = &rule["target"];
    let at = match text(&target["kind"]) {
        "always_true" => None,
        "always_true_except" => Some(Location::NotIn(names_of(blocks, &target["blocks"]))),
        "block_match" => Some(Location::Block(bare(text(&target["blocks"][0])).to_owned())),
        other => panic!("unsupported location predicate {other}"),
    };
    let position = &rule["position"];
    let fade = match text(&position["kind"]) {
        "always_true" => None,
        "axis_aligned_position" => Some(Fade {
            axis: AXES[number(&position["axis"]) as usize],
            chance: (probability(&position["min_chance"]), probability(&position["max_chance"])),
            distance: (position["min_dist"].as_i64().expect("distance") as i32, position["max_dist"].as_i64().expect("distance") as i32),
        }),
        other => panic!("unsupported position predicate {other}"),
    };
    let (to, to_states) = blocks.result(&rule["block"]);
    Rule { from, to, to_states, at, fade }
}

fn float_word(word: &Value) -> f32 {
    real(f32::from_bits(hex(word) as u32) as f64)
}

fn vector_parts(blocks: &Blocks, processors: &Value) -> (Vec<Rule>, Option<String>) {
    let mut rules = Vec::new();
    let mut protect = None;
    for processor in processors.as_array().into_iter().flatten() {
        match text(&processor["kind"]) {
            "rule" => {
                let raw = processor["rules_raw"].as_array().expect("rule words");
                let names = &processor["rules_names"];
                let random_block_match_input = number(&processor["random_block_match_input"]);
                let (input_word, block_word) = (number(&processor["rule_input_word"]) as usize, number(&processor["rule_block_word"]) as usize);
                for start in (0..raw.len()).step_by(number(&processor["rule_words"]) as usize) {
                    assert_eq!(hex(&raw[start + input_word]), random_block_match_input);
                    let input = &names[(start + 2).to_string()];
                    let name = input["deep"].as_str().map_or_else(|| text(&input["info"]["type_name"]), |deep| deep);
                    let (to, to_states) = blocks.result(&names[(start + block_word).to_string()]["info"]["block"]);
                    rules.push(Rule {
                        from: Input::Chance {
                            block: bare(name).to_owned(),
                            chance: float_word(&raw[start + 3]),
                        },
                        to,
                        to_states,
                        at: None,
                        fade: None,
                    });
                }
            }
            "protected" => protect = Some(format!("#{NAMESPACE}{}", text(&processor["protected"]))),
            other => panic!("unsupported processor {other}"),
        }
    }
    (rules, protect)
}

struct Dumps {
    pools: Value,
    rules: Value,
    processors: Value,
    aliases: Value,
}

impl Dumps {
    fn load(folder: &Path) -> Result<Self> {
        Ok(Self {
            pools: read(folder, "pools_raw.json")?,
            rules: read(folder, "rules_raw.json")?,
            processors: read(folder, "procs_raw.json")?,
            aliases: read(folder, "aliases_raw.json")?,
        })
    }
}

fn rule_set(blocks: &Blocks, dumps: &Dumps, element: &Value) -> Option<RuleSet> {
    let part = |key: &str| {
        let address = text(&element[key]);
        (address != "0x0").then(|| &dumps.rules[format!("{key}:{address}")])
    };
    let (extra, protect) = vector_parts(blocks, &dumps.processors[text(&element["processors"])]);
    let (block_rules, tag_rules, actor_rules) = (part("block_rules"), part("tag_rules"), part("actor_rules"));
    if block_rules.is_none() && tag_rules.is_none() && actor_rules.is_none() && extra.is_empty() {
        return None;
    }
    let mut rules: Vec<Rule> = block_rules
        .map(|list| list.as_array().expect("rules").iter().map(|rule| block_rule(blocks, rule)).collect())
        .unwrap_or_default();
    rules.extend(extra);
    let mut set = RuleSet::default();
    let lists: Vec<Option<&Vec<String>>> = rules
        .iter()
        .map(|rule| match &rule.at {
            Some(Location::NotIn(list)) => Some(list),
            _ => None,
        })
        .collect();
    if lists.len() > 1 && lists[0].is_some() && lists.iter().all(|list| *list == lists[0]) {
        set.not_in = lists[0].expect("a list").clone();
        for rule in &mut rules {
            rule.at = None;
        }
    }
    set.rules = rules;
    if let Some(tags) = tag_rules {
        for rule in tags.as_array().expect("tag rules") {
            assert!(rule["source"]["kind"] == "tag_string_matches" && rule["source"]["key"] == "target_pool" && rule["key"] == "target_pool");
            set.swap_pools.insert(bare(text(&rule["source"]["value"])).to_owned(), bare(text(&rule["value"])).to_owned());
        }
    }
    if let Some(actors) = actor_rules {
        set.swap_actors = actors
            .as_array()
            .expect("actor rules")
            .iter()
            .map(|rule| (text(&rule["source"]["actor"]).to_owned(), text(&rule["actor"]).to_owned()))
            .collect();
    }
    set.protect = protect;
    Some(set)
}

fn most_common<T: Copy + PartialEq>(values: &[T]) -> Option<T> {
    let mut best: Option<(T, usize)> = None;
    for value in values {
        let count = values.iter().filter(|other| *other == value).count();
        if best.is_none_or(|(_, top)| count > top) {
            best = Some((*value, count));
        }
    }
    best.map(|(value, _)| value)
}

fn scope_of(users: &BTreeSet<String>) -> String {
    let parts: Vec<Vec<&str>> = users.iter().map(|name| name.split('/').collect()).collect();
    let mut prefix = Vec::new();
    for column in 0..parts.iter().map(Vec::len).min().unwrap_or(0) {
        if parts.iter().any(|part| part[column] != parts[0][column]) {
            break;
        }
        prefix.push(parts[0][column]);
    }
    if prefix.is_empty() { parts[0][0].to_owned() } else { prefix.join("_") }
}

fn source_name(rule: &Rule) -> String {
    match &rule.from {
        Input::Block(block) | Input::Chance { block, .. } => block.clone(),
        Input::AnyOf { .. } => "any".to_owned(),
    }
}

fn summary_of(set: &RuleSet) -> String {
    let (mut inputs, mut outputs): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for rule in &set.rules {
        let source = source_name(rule);
        if !inputs.contains(&source) {
            inputs.push(source);
        }
        if !outputs.contains(&rule.to) {
            outputs.push(rule.to.clone());
        }
    }
    let mut summary = if inputs.is_empty() {
        "rules".to_owned()
    } else {
        format!("{}_to_{}", inputs[..inputs.len().min(2)].join("_"), outputs[..outputs.len().min(2)].join("_"))
    };
    if !set.swap_pools.is_empty() {
        summary = if inputs.is_empty() { "abandoned".to_owned() } else { format!("abandoned_{summary}") };
    }
    summary
}

fn read(folder: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_str(&fs::read_to_string(folder.join(name))?)?)
}

struct Draft {
    fallback: Option<String>,
    entries: Vec<(u32, DraftElement)>,
}

enum DraftElement {
    Empty,
    Feature(String, Projection, PostProcess),
    Template(String, Projection, PostProcess, Option<String>, bool),
}

impl DraftElement {
    fn style(&self) -> Option<(Projection, PostProcess)> {
        match self {
            Self::Empty => None,
            Self::Feature(_, projection, post_process) | Self::Template(_, projection, post_process, _, _) => Some((*projection, *post_process)),
        }
    }
}

#[derive(Default)]
struct Catalog {
    sets: BTreeMap<String, RuleSet>,
    uses: BTreeMap<String, BTreeSet<String>>,
    drafts: BTreeMap<String, Draft>,
}

impl Catalog {
    fn register_rules(&mut self, set: RuleSet, pool: &str) -> String {
        let key = format!("{set:?}");
        self.sets.entry(key.clone()).or_insert(set);
        self.uses.entry(key.clone()).or_default().insert(pool.to_owned());
        key
    }
}

fn weighted_runs(templates: &Value) -> Vec<(&str, u32)> {
    let mut runs: Vec<(&str, u32)> = Vec::new();
    for template in templates.as_array().expect("templates") {
        match runs.last_mut() {
            Some((last, weight)) if *last == text(template) => *weight += 1,
            _ => runs.push((text(template), 1)),
        }
    }
    runs
}

fn draft_element(blocks: &Blocks, dumps: &Dumps, catalog: &mut Catalog, pool: &str, template: &str) -> DraftElement {
    let element = &dumps.pools["elements"][template];
    let kind = element["kind"].as_str().expect("element kinds are missing, capture the dumps again with gdb/jigsaw/dump_all.py");
    assert!(matches!(kind, "single" | "feature" | "empty"), "unsupported pool element {kind}");
    if kind == "empty" {
        return DraftElement::Empty;
    }
    let settings = &element["settings"];
    let reload = number(&settings[2]) != 0;
    assert!(!reload || kind != "feature", "feature elements do not reload loot tables");
    let projection = PROJECTION[number(&settings[0]) as usize];
    let post_process = POST_PROCESS[number(&settings[1]) as usize];
    let name = bare(text(&element["location"])).to_owned();
    if kind == "feature" {
        return DraftElement::Feature(name, projection, post_process);
    }
    let rules = rule_set(blocks, dumps, element).map(|set| catalog.register_rules(set, pool));
    DraftElement::Template(name, projection, post_process, rules, reload)
}

fn read_pools(blocks: &Blocks, dumps: &Dumps) -> Catalog {
    let mut catalog = Catalog::default();
    for pool in dumps.pools["pools"].as_array().expect("pools") {
        let identifier = bare(text(&pool["name"])).to_owned();
        if PACK_PREFIXES.iter().any(|prefix| identifier.starts_with(prefix)) || identifier == "empty" {
            continue;
        }
        let entries = weighted_runs(&pool["templates"])
            .into_iter()
            .map(|(template, weight)| (weight, draft_element(blocks, dumps, &mut catalog, &identifier, template)))
            .collect();
        let fallback = bare(text(&pool["fallback"]));
        let draft = Draft {
            fallback: (fallback != "empty").then(|| fallback.to_owned()),
            entries,
        };
        catalog.drafts.insert(identifier, draft);
    }
    catalog
}

fn rule_set_names(catalog: &Catalog) -> BTreeMap<String, String> {
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (key, set) in &catalog.sets {
        let base = format!("{}__{}", scope_of(&catalog.uses[key]), summary_of(set));
        let (mut candidate, mut count) = (base.clone(), 2);
        while names.values().any(|name| *name == candidate) {
            candidate = format!("{base}_{count}");
            count += 1;
        }
        names.insert(key.clone(), candidate);
    }
    names
}

fn build_pool(draft: &Draft, family: &mut Family, catalog: &Catalog, names: &BTreeMap<String, String>) -> Pool {
    let styles: Vec<(Projection, PostProcess)> = draft.entries.iter().filter_map(|(_, element)| element.style()).collect();
    let projection = most_common(&styles.iter().map(|style| style.0).collect::<Vec<_>>()).unwrap_or_default();
    let post_process = most_common(&styles.iter().map(|style| style.1).collect::<Vec<_>>()).unwrap_or_default();
    let overrides =
        |own_projection: Projection, own_post_process: PostProcess| ((own_projection != projection).then_some(own_projection), (own_post_process != post_process).then_some(own_post_process));
    let elements = draft
        .entries
        .iter()
        .map(|(weight, element)| match element {
            DraftElement::Empty => Element::Empty { weight: *weight },
            DraftElement::Feature(feature, own_projection, own_post_process) => {
                let (projection, post_process) = overrides(*own_projection, *own_post_process);
                Element::Feature {
                    feature: feature.clone(),
                    weight: *weight,
                    projection,
                    post_process,
                }
            }
            DraftElement::Template(location, own_projection, own_post_process, rules, reload) => {
                let (projection, post_process) = overrides(*own_projection, *own_post_process);
                if let Some(key) = rules {
                    family.rule_sets.insert(names[key].clone(), catalog.sets[key].clone());
                }
                Element::Template {
                    location: location.clone(),
                    weight: *weight,
                    rules: rules.as_ref().map(|key| names[key].clone()),
                    projection,
                    post_process,
                    reload_actor_loot_tables: *reload,
                }
            }
        })
        .collect();
    Pool {
        fallback: draft.fallback.clone(),
        projection,
        post_process,
        elements,
    }
}

fn build_families(catalog: &Catalog, names: &BTreeMap<String, String>) -> BTreeMap<&'static str, Family> {
    let mut families: BTreeMap<&str, Family> = FAMILIES.iter().map(|family| (*family, Family::default())).collect();
    for (identifier, draft) in &catalog.drafts {
        let family = families.get_mut(identifier.split('/').next().expect("a family")).expect("a known family");
        let pool = build_pool(draft, family, catalog, names);
        family.pools.insert(identifier.clone(), pool);
    }
    families
}

fn write_families(output: &Path, families: &BTreeMap<&str, Family>) -> Result<()> {
    fs::create_dir_all(output)?;
    for (family, data) in families {
        fs::write(output.join(format!("{family}.json")), data.render())?;
    }
    Ok(())
}

pub fn jigsaw(dumps: &Path, output: &Path) -> Result<()> {
    let dumps = Dumps::load(dumps)?;
    let catalog = read_pools(&Blocks::load(), &dumps);
    let names = rule_set_names(&catalog);
    write_families(output, &build_families(&catalog, &names))?;
    write_aliases(&dumps.aliases, &output.join(TRIAL_CHAMBERS_STRUCTURE))?;
    println!("{} pools, {} rule sets", catalog.drafts.len(), catalog.sets.len());
    Ok(())
}

fn write_aliases(aliases: &Value, path: &Path) -> Result<()> {
    let objects = &aliases["objects"];
    let direct = |member: &Value| {
        let object = &objects[text(member)];
        json!({"alias": object["id"], "target": object["target"], "type": "minecraft:direct"})
    };
    let mut seen = BTreeSet::new();
    let mut groups = Vec::new();
    for address in aliases["root_order"].as_array().expect("root order") {
        if !seen.insert(text(address)) {
            continue;
        }
        let object = &objects[text(address)];
        let entries: Vec<Value> = match text(&object["kind"]) {
            "group" => object["groups"]
                .as_array()
                .expect("groups")
                .iter()
                .map(|group| json!({"data": group[1].as_array().expect("members").iter().map(direct).collect::<Vec<_>>(), "weight": group[0]}))
                .collect(),
            "random" => object["targets"]
                .as_array()
                .expect("targets")
                .iter()
                .map(|target| json!({"data": [{"alias": object["id"], "target": target[1], "type": "minecraft:direct"}], "weight": target[0]}))
                .collect(),
            _ => continue,
        };
        groups.push(json!({"type": "minecraft:random_group", "groups": entries}));
    }
    let mut structure: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    structure["minecraft:jigsaw"]["pool_aliases"] = Value::Array(groups);
    fs::write(path, serde_json::to_string_pretty(&sorted(structure))? + "\n")?;
    Ok(())
}

fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, sorted(value))).collect::<BTreeMap<_, _>>().into_iter().collect()),
        Value::Array(list) => Value::Array(list.into_iter().map(sorted).collect()),
        other => other,
    }
}
