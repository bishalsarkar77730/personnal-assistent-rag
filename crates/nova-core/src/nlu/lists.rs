use super::text::Token;
use super::{Intent, POLITE, QUESTION, cut, has, is_negated, raw};

pub(super) fn answer(text: &str, ts: &[Token]) -> Option<Intent> {
    if ts.is_empty() || ts.len() > 5 || text.trim_end().ends_with('?') {
        return None;
    }
    let every = |f: fn(Option<&Token>) -> bool| ts.iter().all(|t| f(Some(t)) || has(&POLITE, t));
    let some = |f: fn(Option<&Token>) -> bool| ts.iter().any(|t| f(Some(t)));

    let hush: fn(Option<&Token>) -> bool = |t| is!(t, "chup stop bas shut quiet silence khamosh enough bolna shant");
    if some(hush)
        && every(|t| {
            is!(
                t,
                "chup stop bas shut quiet silence khamosh enough bolna shant band karo kar kardo do ho jao raho hojao it now talking speaking please be up ab"
            )
        })
        && (!some(|t| is!(t, "shut")) || some(|t| is!(t, "up")))
        && (!some(|t| is!(t, "bolna")) || some(|t| is!(t, "band stop bas")))
    {
        return Some(Intent::StopTalking);
    }

    let forbids = ts.iter().any(|t| matches!(raw(text, t).to_lowercase().as_str(), "mat" | "मत" | "don't" | "don’t" | "dont"));
    let refuses: fn(Option<&Token>) -> bool = |t| is!(t, "nahi nahin no nope nah cancel kainsil rehne rahne chhodo");
    if (forbids || some(refuses))
        && every(|t| {
            is!(
                t,
                "nahi nahin no nope nah cancel kainsil rehne rahne chhodo mat dont do karo kar karna kardo de it that hai ji thanks thank you chahiye"
            )
        })
    {
        return Some(Intent::No);
    }

    let agrees: fn(Option<&Token>) -> bool =
        |t| is!(t, "haan han haanji hanji yes yeah yep yup ok okay oke sure bilkul confirm confirmed ji");
    let phrase = |a: fn(Option<&Token>) -> bool, b: fn(Option<&Token>) -> bool| ts.windows(2).any(|w| a(w.first()) && b(w.get(1)));
    let go_on = phrase(|t| is!(t, "kar"), |t| is!(t, "do dijiye de"))
        || phrase(|t| is!(t, "go"), |t| is!(t, "ahead"))
        || phrase(|t| is!(t, "do"), |t| is!(t, "it"))
        || phrase(|t| is!(t, "theek thik sahi"), |t| is!(t, "hai he"))
        || some(|t| is!(t, "karo kardo"));
    let only_glue = every(|t| {
        is!(
            t,
            "haan han haanji hanji yes yeah yep yup ok okay oke sure bilkul confirm confirmed ji kar karo kardo do de dijiye it go ahead theek thik sahi hai he zaroor"
        )
    });
    (only_glue && (some(agrees) || go_on)).then_some(Intent::Yes)
}

pub(super) fn weather(text: &str, ts: &[Token]) -> Option<Intent> {
    if ts.len() > 14 || is_negated(text, ts) {
        return None;
    }
    let sky = |t: &Token| is!(Some(t), "weather mausam mosam vedar forecast");
    let heat = |t: &Token| is!(Some(t), "temperature taapman tapman temprechar temparechar");
    let rain = |t: &Token| is!(Some(t), "barish baarish rain barsaat baris");
    let (by_sky, by_heat, by_rain) = (ts.iter().any(sky), ts.iter().any(heat), ts.iter().any(rain));
    if !(by_sky || by_heat || by_rain) {
        return None;
    }
    let asks_rain = ts.iter().any(|t| is!(Some(t), "will kya hogi hoga chance")) || text.trim_end().ends_with('?');
    if !by_sky && !by_heat && !asks_rain {
        return None;
    }
    let glue = |t: &Token| {
        sky(t)
            || heat(t)
            || rain(t)
            || has(&POLITE, t)
            || is!(
                Some(t),
                "aaj kal abhi parso today tomorrow tonight now kaisa kaisi kaise hai hain he rahega rahegi hoga hogi kya what whats hows how is the like will it be ho rahi raha batao bata do karo tell me show check baahar bahar outside ka ki ke mein me men report update current currently kitna kitni right going to there any chance of in for at this week weekend yahan here my mere city sheher shahar area idhar today's todays haal jaankari jankari give"
            )
    };
    let gaps: Vec<usize> = (0..ts.len()).filter(|i| !glue(&ts[*i])).collect();
    let (Some(&a), Some(&b)) = (gaps.first(), gaps.last()) else {
        return Some(Intent::Weather(None));
    };
    if b - a + 1 != gaps.len() || gaps.len() > 3 {
        return None;
    }
    let place = &ts[a..=b];
    let odd = place.iter().any(|t| {
        has(&QUESTION, t)
            || is!(Some(t), "acha achha achhe good nice bad kharab suhana lovely great hot cold beautiful pleasant garam thanda favourite favorite app widget kholo open song gaana film movie wow bahut very so station channel cpu gpu oven room fever body water paani general detail")
    });
    let before = a.checked_sub(1).and_then(|i| ts.get(i));
    let after = ts.get(b + 1);
    let within = is!(before, "in") || is!(after, "mein me men");
    let marked = within || by_sky && (is!(before, "for at of") || is!(after, "ka ki ke"));
    let states = ts.iter().any(|t| is!(Some(t), "is hai hain he"));
    let short = by_sky && ts.len() <= 3 && !states && (before.is_some_and(sky) || after.is_some_and(sky));
    (!odd && (marked || short)).then(|| Intent::Weather(Some(cut(text, place).to_string())))
}
