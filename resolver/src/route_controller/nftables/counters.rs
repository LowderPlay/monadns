use std::collections::HashMap;

fn labels(name: &str) -> Option<(&'static str, &'static str, &str)> {
    let mut parts = name.strip_prefix("cnt_")?.splitn(3, '_');
    let family = match parts.next()? {
        "v4" => "ipv4",
        "v6" => "ipv6",
        _ => return None,
    };
    let direction = match parts.next()? {
        "tx" => "tx",
        "rx" => "rx",
        _ => return None,
    };
    Some((family, direction, parts.next().unwrap_or("total")))
}

pub(super) async fn publish(table: &str) -> anyhow::Result<()> {
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct NftOutput {
        nftables: Vec<HashMap<String, serde_json::Value>>,
    }

    #[derive(Deserialize)]
    struct CounterData {
        table: String,
        name: String,
        packets: u64,
        bytes: u64,
    }

    let raw_json = nftables::helper::get_current_ruleset_raw_async(
        nftables::helper::DEFAULT_NFT,
        &["list", "counters"],
    )
    .await?;

    let output: NftOutput = serde_json::from_str(&raw_json)?;

    for mut obj in output.nftables {
        let Some(value) = obj.remove("counter") else {
            continue;
        };
        let counter: CounterData = serde_json::from_value(value)?;
        if counter.table != table {
            continue;
        }
        let packets = counter.packets as f64;
        let bytes = counter.bytes as f64;
        if let Some(kind) = counter.name.strip_prefix("cnt_steering_") {
            if matches!(kind, "subnet" | "fakeip") {
                metrics::gauge!("steering_hits", "type" => kind.to_owned()).set(packets);
                metrics::gauge!("steering_bytes", "type" => kind.to_owned()).set(bytes);
            }
        } else if let Some((family, direction, interface)) = labels(&counter.name) {
            metrics::gauge!("intercepted_packets", "family" => family, "direction" => direction, "interface" => interface.to_owned()).set(packets);
            metrics::gauge!("intercepted_bytes", "family" => family, "direction" => direction, "interface" => interface.to_owned()).set(bytes);
        }
    }
    Ok(())
}

#[test]
fn parses_totals_and_preserves_interface_names() {
    assert_eq!(labels("cnt_v4_rx"), Some(("ipv4", "rx", "total")));
    assert_eq!(labels("cnt_v6_tx_wg_us"), Some(("ipv6", "tx", "wg_us")));
    assert_eq!(labels("cnt_v4_rxother"), None);
}
