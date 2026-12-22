<script lang="ts">
	import ScanSearch from "@lucide/svelte/icons/scan-search";
	import ArrowRight from "@lucide/svelte/icons/arrow-right";
	import { Button } from "$lib/components/ui/button";
	import { Input } from "$lib/components/ui/input";
	import { Badge } from "$lib/components/ui/badge";
	import { Card } from "$lib/components/ui/card";
	import { api, type Decision } from "./api";

	let value = $state("");
	let isIp = $derived(value.includes(":") || /^\d+(\.\d+){3}$/.test(value.trim()));
	let result = $state<Decision | null>();
	let defaultDns = $state("");
	let busy = $state(false);
	let error = $state("");

	async function test() {
		if (busy || !value.trim()) return;
		busy = true;
		error = "";
		result = undefined;
		try {
			const decision = await api.testRule(value.trim());
			defaultDns = decision === null && !isIp ? (await api.dashboard()).default_dns_egress : "";
			result = decision;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
	function decisionRows(result: Decision) {
		return [
			[
				"Configured interface",
				result.configured === "default" ? "Default (" + result.preferred + ")" : result.configured,
			],
			["Effective interface", result.effective],
			...(result.dns_egress ? [["Upstream DNS", result.dns_egress]] : []),
			["Firewall mark", result.fwmark],
			["Routing table", result.table_id],
		];
	}
</script>

<div class="space-y-6">
	<div>
		<h1>Rule tester</h1>
		<p class="text-muted-foreground mt-1">
			Preview routing for a new connection using the current rules and interface health.
		</p>
	</div>
	<Card class="panel">
		<form
			class="space-y-3"
			onsubmit={(e) => {
				e.preventDefault();
				void test();
			}}
		>
			<label for="target">Domain or IP address</label>
			<div class="flex flex-col sm:flex-row gap-3 mt-2">
				<Input
					id="target"
					placeholder="example.org, 192.0.2.1 or 2001:db8::1"
					bind:value
					disabled={busy}
					oninput={() => {
						result = undefined;
						error = "";
					}}
					required
				/>
				<Button size="lg" type="submit" disabled={busy || !value.trim()}>
					<ScanSearch />{busy ? "Testing…" : "Test rule"}
				</Button>
			</div>
			<p class="hint">
				Checks domain names and IP addresses separately. No DNS queries or network probes are sent.
			</p>
		</form>
		{#if error}<p role="alert" class="text-destructive">{error}</p>{/if}
	</Card>
	<div aria-live="polite">
		{#if result}
			<Card class="panel">
				<div class="flex justify-between gap-2">
					<h2>Matching policy</h2>
					<Badge variant="secondary">{result.policy}</Badge>
				</div>
				<div class="flex flex-wrap items-center gap-3 text-lg font-semibold">
					<span class="break-all">{result.pattern}</span><ArrowRight
						class="size-4 text-muted-foreground"
					/><span class="text-primary">{result.effective}</span>
					{#if result.preferred !== result.effective}<Badge>Failover active</Badge>{/if}
				</div>
				<dl class="fields border-t pt-5">
					{#each decisionRows(result) as [label, detail]}
						<div>
							<dt class="hint">{label}</dt>
							<dd class="font-medium">{detail}</dd>
						</div>
					{/each}
					{#if result.source}<div class="sm:col-span-2">
							<dt class="hint">List source</dt>
							<dd class="break-all">{result.source}</dd>
						</div>{/if}
				</dl>
				<p class="hint">
					IP policy changes can take a few seconds to reach the routing table. Established connections
					keep their original path.
				</p>
			</Card>
		{:else if result === null}
			<Card class="panel">
				<h2>No matching policy</h2>
				<p class="text-muted-foreground break-words">
					No active rule or list matches {value.trim()}. {isIp
						? "Normal system routing applies."
						: "Resolved addresses may still match IP policies."}
					{#if defaultDns}Upstream DNS uses {defaultDns === "system"
							? "system routing"
							: defaultDns}.{/if}
				</p>
			</Card>
		{/if}
	</div>
</div>
