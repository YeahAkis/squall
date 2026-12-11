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
