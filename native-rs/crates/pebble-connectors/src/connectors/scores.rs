// Live scores (plugins/scores): ESPN's public scoreboard, football leagues (eng.1, ned.1…) or US sports (nba, nfl, nhl,
// mlb). Every 30 s while your team plays, every 5–15 minutes otherwise.
// shortcut: ESPN's scoreboard has no published contract; if it changes, this connector breaks (football-data.org with a
// free key would be the stable alternative).
use super::*;
use crate::api::{number, text_of};

pub(crate) const DEF: Def = Def {
    id: "scores", name: "Live scores", icon: "⚽",
    description: "Your team's match live in the island (score and minute), with a notification for every goal. From ESPN's unofficial scoreboard endpoint (no account; not a documented API, so it may stop working).",
    secrets: &[],
    fields: || vec![
        field("team", "Your team, e.g. Arsenal, Ajax, Real Madrid", FieldKind::Text, true, Value::Null),
        field("league", "ESPN league code: eng.1 (Premier League), ned.1, esp.1, uefa.champions, or nba / nfl / nhl / mlb", FieldKind::Text, false, json!("eng.1")),
    ],
    make: || Box::new(Scores::default()),
};

/// Each sport's icon, and the key of what a score change is called (basketball scores every minute: no alert).
pub(crate) fn kind(league: &str) -> (&'static str, Option<&'static str>) {
    match league { "nba" => ("🏀", None), "nfl" => ("🏈", Some("x.scores.score")), "nhl" => ("🏒", Some("x.scores.goal")), "mlb" => ("⚾", Some("x.scores.run")), _ => ("⚽", Some("x.scores.goal")) }
}

pub(crate) fn board_url(league: &str) -> String {
    let path = match league { "nba" => "basketball/nba".into(), "nfl" => "football/nfl".into(), "nhl" => "hockey/nhl".into(), "mlb" => "baseball/mlb".into(), l => format!("soccer/{l}") };
    format!("https://site.api.espn.com/apis/site/v2/sports/{path}/scoreboard")
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Game { pub id: String, pub state: String, pub score: String, pub goals: f64, pub clock: String, pub detail: String, pub date: String, pub link: Option<String> }

/// Your team's game on the scoreboard (by its full or short name), or None.
pub(crate) fn find_game(board: &Value, team: &str) -> Option<Game> {
    let team = team.to_lowercase();
    let game = board["events"].as_array()?.iter().find(|e| e["competitions"][0]["competitors"].as_array().is_some_and(|cs| cs.iter().any(|c| {
        ["displayName", "shortDisplayName"].iter().any(|k| text_of(c["team"].get(*k)).to_lowercase().contains(&team))
    })))?;
    let comp = &game["competitions"][0];
    let side = |s: &str| comp["competitors"].as_array().and_then(|cs| cs.iter().find(|c| c["homeAway"] == s)).cloned().unwrap_or_default();
    let (home, away) = (side("home"), side("away"));
    Some(Game {
        id: text_of(game.get("id")),
        state: text_of(game["status"]["type"].get("state")),
        score: format!("{} {}–{} {}", text_of(home["team"].get("abbreviation")), text_of(home.get("score")), text_of(away.get("score")), text_of(away["team"].get("abbreviation"))),
        goals: number(&home["score"]) + number(&away["score"]),
        clock: text_of(game["status"].get("displayClock")),
        detail: text_of(game["status"]["type"].get("shortDetail")),
        date: text_of(game.get("date")),
        link: game["links"][0]["href"].as_str().map(String::from),
    })
}

/// "2026-12-05T20:00Z" (ESPN's UTC times) → ms
pub(crate) fn utc_ms(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<u32>().ok();
    let (y, mo, d, h, mi) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    let sec = if s.as_bytes().get(16) == Some(&b':') { n(17..19).unwrap_or(0) } else { 0 };
    Some((pebble_core::time::days_from_civil(i64::from(y), mo, d) * 86_400 + i64::from(h * 3600 + mi * 60 + sec)) * 1000)
}

#[derive(Default)]
pub(crate) struct Scores { next: i64 }

impl Connector for Scores {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(30)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        if cx.now < self.next { return Ok(()) }
        let league = cx.str("league");
        let league = if league.is_empty() { "eng.1".to_string() } else { league };
        let (icon, alert) = kind(&league);
        let board = cx.json(&board_url(&league), &[])?;
        let Some(game) = find_game(&board, &cx.str("team")) else {
            cx.remove("live"); cx.remove("card");
            self.next = cx.now + 15 * 60_000;
            return Ok(());
        };
        if game.state == "in" {
            cx.show("live", widget(Kind::Activity, &t("x.scores.live", &[]), format!("{} · {}", game.score, game.clock), icon, Tone::Plain));
            let before = cx.stored(&game.id).map(number);
            if let Some(title) = alert && before.is_some_and(|b| game.goals > b) { cx.notify(&t(title, &[]), &game.score, game.link.clone()) }
            cx.set_stored(&game.id.clone(), json!(game.goals));
            self.next = 0;
        } else {
            cx.remove("live");
            self.next = cx.now + if game.state == "pre" { 5 } else { 15 } * 60_000;
        }
        let line = if game.state == "pre" { utc_ms(&game.date).map(pebble_core::time::day_time).unwrap_or(game.date.clone()) } else { game.detail.clone() };
        cx.show("card", Widget { items: lines([line]), link: game.link.clone(), ..widget(Kind::Card, &t("x.scores.title", &[]), game.score.clone(), icon, Tone::Plain) });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    fn board(state: &str, home: u32, away: u32) -> String {
        json!({ "events": [{ "id": "401", "date": "2026-12-05T20:00Z", "status": { "displayClock": "67'", "type": { "state": state, "shortDetail": "FT" } },
            "links": [{ "href": "https://www.espn.com/soccer/match/_/gameId/401" }],
            "competitions": [{ "competitors": [
                { "homeAway": "home", "score": home.to_string(), "team": { "displayName": "Arsenal", "shortDisplayName": "Arsenal", "abbreviation": "ARS" } },
                { "homeAway": "away", "score": away.to_string(), "team": { "displayName": "Chelsea", "shortDisplayName": "Chelsea", "abbreviation": "CHE" } }] }] }] }).to_string()
    }

    #[test]
    #[ignore = "network"]
    fn espn_live() {
        let c = cx("scores", json!({}), std::sync::Arc::new(crate::api::http));
        assert!(c.json(&board_url("eng.1"), &[]).unwrap()["events"].is_array());
    }

    #[test]
    fn espn_scoreboard() {
        let g = find_game(&serde_json::from_str(&board("in", 2, 1)).unwrap(), "arsenal").unwrap();
        assert_eq!((g.score.as_str(), g.goals, g.clock.as_str(), g.id.as_str()), ("ARS 2–1 CHE", 3.0, "67'", "401"));
        assert!(find_game(&serde_json::from_str(&board("in", 2, 1)).unwrap(), "ajax").is_none());
        assert_eq!(kind("nba"), ("🏀", None), "a basket is no alert");
        assert_eq!(kind("eng.1").1, Some("x.scores.goal"));
        assert_eq!(board_url("nba"), "https://site.api.espn.com/apis/site/v2/sports/basketball/nba/scoreboard");
        assert_eq!(utc_ms("2026-12-04T12:00Z"), Some(1_796_385_600_000));
    }

    #[test]
    fn live_in_the_island_and_goal_per_goal() {
        let url = board_url("eng.1");
        let mut c = cx("scores", json!({ "team": "Arsenal", "league": "eng.1" }), fake(vec![(&url, 200, &board("in", 1, 0))]).0);
        let mut s = Scores::default();
        s.run(&mut c).unwrap();
        assert_eq!(shown(&c, "live").unwrap().text, "ARS 1–0 CHE · 67'");
        assert!(notices(&c).is_empty(), "the first look is no news");
        c.net.fetch = fake(vec![(&url, 200, &board("in", 2, 0))]).0;
        s.run(&mut c).unwrap();
        assert_eq!(notices(&c), [("Goal!".to_string(), "ARS 2–0 CHE".to_string())]);
        c.net.fetch = fake(vec![(&url, 200, &board("post", 2, 0))]).0;
        s.run(&mut c).unwrap();
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "FT");
        assert_eq!(s.next, c.now + 15 * 60_000);
    }
}
