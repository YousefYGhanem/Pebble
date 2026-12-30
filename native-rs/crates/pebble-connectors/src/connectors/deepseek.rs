// DeepSeek balance (plugins/deepseek): GET /user/balance with your API key every 10 minutes.
use super::*;

pub(crate) const DEF: Def = Def {
    id: "deepseek", name: "DeepSeek balance", icon: "agents",
    description: "Your DeepSeek API balance as a chip, with a warning when it runs low.",
    secrets: &["apiKey"],
    fields: || vec![
        field("apiKey", "Your DeepSeek API key (stored encrypted)", FieldKind::Text, true, Value::Null),
        field("lowBelow", "Warn when the balance is below", FieldKind::Number, false, json!(2)),
    ],
    make: || Box::new(DeepSeek),
};

pub(crate) struct DeepSeek;

impl Connector for DeepSeek {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(600)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let auth = format!("Bearer {}", cx.secret("apiKey")?);
        let b = cx.json("https://api.deepseek.com/user/balance", &[("Authorization", &auth)])?;
        let Some(info) = b["balance_infos"].get(0) else { return Ok(()) };
        let total = crate::api::number(&info["total_balance"]);
        let sign = if info["currency"] == "CNY" { "¥" } else { "$" };
        let low = total < cx.num("lowBelow", 2.0);
        let tone = if low { Tone::Warn } else { Tone::Ok };
        let money = format!("{sign}{total:.2}");
        cx.show("balance", Widget { value: Some(money.clone()), ..widget(Kind::Chip, "", money.clone(), "", tone) });
        let items = if b["is_available"] == true { vec![] } else { lines([t("x.deepseek.off", &[])]) };
        cx.show("card", Widget { items, link: Some("https://platform.deepseek.com/usage".into()), ..widget(Kind::Card, "DeepSeek", t("x.deepseek.left", &[("money", &money)]), "agents", tone) });
        if low && cx.stored("warned") != Some(&json!(true)) {
            cx.notify(&t("x.deepseek.low", &[]), &t("x.deepseek.leftOver", &[("money", &money)]), Some("https://platform.deepseek.com/top_up".into()));
        }
        cx.set_stored("warned", json!(low));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn balance_chip_card_and_one_warning_when_low() {
        let (f, asked) = fake(vec![("https://api.deepseek.com/user/balance", 200, r#"{"is_available":true,"balance_infos":[{"currency":"USD","total_balance":"1.50"}]}"#)]);
        let mut c = cx("deepseek", json!({ "lowBelow": 2 }), f);
        c.secrets.insert("apiKey".into(), "sk-1".into());
        DeepSeek.run(&mut c).unwrap();
        let chip = shown(&c, "balance").unwrap();
        assert_eq!((chip.text.as_str(), chip.tone), ("$1.50", Tone::Warn));
        assert_eq!(shown(&c, "card").unwrap().text, "$1.50 left");
        assert_eq!(notices(&c).len(), 1);
        DeepSeek.run(&mut c).unwrap();
        assert_eq!(notices(&c).len(), 1, "warned once");
        assert_eq!(asked.lock().unwrap()[0], "https://api.deepseek.com/user/balance Bearer sk-1");
    }
}
