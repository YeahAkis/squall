mod common;

use squall::ecosystem::{self};

const SCHEMA: &[u8] = include_bytes!("fixtures/schema.json");

#[test]
fn bepinex_games_only() {
    let games = ecosystem::parse(SCHEMA).unwrap();
    let slugs: Vec<&str> = games.iter().map(|game| game.slug.as_str()).collect();
    assert_eq!(slugs, ["no-steam", "lethal-company", "peak"]);
    assert_eq!(games[0].steam_id, 0);
}

#[test]
fn display_names() {
    let json = r#"{"games":{
        "lethal-company":{"label":"lethal-company","meta":{"displayName":"Lethal Company"},
            "r2modman":[{"packageLoader":"bepinex"}]},
        "repo":{"label":"repo","thunderstore":{"displayName":"R.E.P.O."},
            "r2modman":[{"packageLoader":"bepinex"}]}}}"#;
    let games = ecosystem::parse(json.as_bytes()).unwrap();
    let names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
    assert_eq!(names, ["Lethal Company", "R.E.P.O."]);
}
