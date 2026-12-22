<script lang="ts">
	import { interfaceState } from "./interfaceState";
	import { onMount } from "svelte";
	import Activity from "@lucide/svelte/icons/activity";
	import Clock from "@lucide/svelte/icons/clock";
	import ShieldCheck from "@lucide/svelte/icons/shield-check";
	import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
	import RefreshCw from "@lucide/svelte/icons/refresh-cw";
	import Cable from "@lucide/svelte/icons/cable";
	import Layers from "@lucide/svelte/icons/layers";
	import { Card } from "$lib/components/ui/card";
	import { Badge } from "$lib/components/ui/badge";
	import { Button } from "$lib/components/ui/button";
	import { api, type DashboardData, type Sample } from "./api";

	let data = $state.raw<DashboardData>();
	let error = $state("");
	let busy = $state(false);
	let updated = $state("");
	async function refresh() {
		if (busy) return;
		busy = true;
		try {
			data = await api.dashboard();
			error = "";
			updated = new Date().toLocaleTimeString();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
	onMount(() => {
		void refresh();
		const timer = setInterval(() => {
			if (!document.hidden) void refresh();
		}, 5000);
		return () => clearInterval(timer);
	});

	function uptime(seconds: number) {
		const hours = Math.floor(seconds / 3600);
		const minutes = Math.floor((seconds % 3600) / 60);
		if (hours >= 24) return Math.floor(hours / 24) + "d " + (hours % 24) + "h";
		if (hours) return hours + "h " + minutes + "m";
		return minutes + "m " + (seconds % 60) + "s";
	}
	function points(history: Sample[], key: keyof Sample, max: number) {
		return history
			.map((sample, i) => [(1000 * i) / (history.length - 1), 180 * (1 - sample[key] / max)].join(","))
			.join(" ");
	}
	function metrics(traffic: DashboardData["traffic"]) {
		const { totals } = traffic;
		return [
			{
				name: "DNS queries",
				icon: Activity,
				value: totals.queries.toLocaleString(),
				note: "Uptime " + uptime(traffic.uptime_seconds),
			},
			{
				name: "Intercepted",
				icon: ShieldCheck,
				value: totals.intercepted.toLocaleString(),
				note: totals.queries
					? ((totals.intercepted * 100) / totals.queries).toFixed(1) + "% of queries"
					: "No queries yet",
			},
			{
				name: "Avg. latency",
				icon: Clock,
				value: traffic.average_ms === null ? "—" : traffic.average_ms.toFixed(1) + " ms",
				note: "Resolution time",
			},
			{
				name: "Failures",
				icon: TriangleAlert,
				value: totals.failures.toLocaleString(),
				note: "SERVFAIL responses",
			},
		];
	}
	function policyRows(policies: DashboardData["policies"]) {
		return [
			["Enabled domain rules", policies.domain_rules],
			["Enabled IP rules", policies.ip_rules],
			["Domain lists", policies.domain_lists],
			["IP lists", policies.ip_lists],
			["Active fake IP leases", policies.active_leases],
		];
	}
</script>

<div class="space-y-6">
	<div class="page-heading">
		<div>
			<h1>Dashboard</h1>
			<p class="mt-1 text-muted-foreground">DNS activity and routing since the resolver started.</p>
		</div>
		<div class="flex items-center gap-3">
			{#if updated}<span class="hint flex gap-2 items-center">
					<span class="size-2 rounded-full {error ? 'bg-destructive' : 'bg-emerald-500'}"></span>{error
						? "Last update"
						: "Updated"}
					{updated}
				</span>{/if}
			<Button
				size="icon"
				variant="outline"
				aria-label="Refresh dashboard"
				disabled={busy}
				onclick={refresh}
			>
				<RefreshCw class={busy ? "animate-spin" : ""} />
			</Button>
		</div>
	</div>
	{#if error}<p class="text-destructive" role="alert">{error}</p>{/if}
	{#if data}
		{const { traffic, policies } = $derived(data)}
		{const { history } = $derived(traffic)}
		{const max = $derived(Math.max(4, Math.ceil(Math.max(...history.map((s) => s.queries)) / 4) * 4))}
		<div class="grid grid-cols-2 lg:grid-cols-4 gap-3 sm:gap-4">
			{#each metrics(traffic) as metric}
				<Card class="ring-border gap-2 p-4 sm:p-5">
					<div
						class="flex items-center gap-1 justify-between text-muted-foreground font-medium text-xs sm:text-sm"
					>
						{metric.name}<metric.icon class="size-4 shrink-0 text-primary" />
					</div>
					<div class="font-semibold tracking-tight text-xl sm:text-2xl tabular-nums break-all">
						{metric.value}
					</div>
					<p class="hint">{metric.note}</p>
				</Card>
			{/each}
		</div>
		<Card class="panel">
			<div class="page-heading">
				<div>
					<h2>Query volume</h2>
					<p class="hint">Queries per {traffic.bucket_seconds} seconds</p>
				</div>
				<div class="flex flex-wrap gap-4 text-xs text-muted-foreground">
					{#each [["Total", "bg-primary"], ["Intercepted", "bg-emerald-500"], ["Failures", "bg-destructive"]] as [name, color]}
						<span class="flex items-center gap-1.5">
							<span class="size-2 rounded-full {color}"></span>{name}
						</span>
					{/each}
				</div>
			</div>
			<div class="pl-9 pb-6 pt-2">
				<div class="relative h-40">
					{#each [0, 1, 2, 3, 4] as n}
						<div class="absolute w-full border-t border-dashed" style:top={n * 25 + "%"}>
							<span class="absolute right-full pr-2 -translate-y-1/2 text-xs text-muted-foreground">
								{((max * (4 - n)) / 4).toLocaleString(undefined, { notation: "compact" })}
							</span>
						</div>
					{/each}
					<svg
						class="absolute inset-0 w-full h-full overflow-visible"
						viewBox="0 0 1000 180"
						preserveAspectRatio="none"
						role="img"
						aria-label="DNS traffic over the last ten minutes"
					>
						<defs>
							<linearGradient id="activity-fill" x2="0" y2="1">
								<stop stop-color="var(--primary)" stop-opacity=".28" /><stop
									offset="1"
									stop-color="var(--primary)"
									stop-opacity=".01"
								/>
							</linearGradient>
						</defs>
						<polygon
							points={"0,180 " + points(history, "queries", max) + " 1000,180"}
							fill="url(#activity-fill)"
						/>
						{#each ["queries", "intercepted", "failures"] as key}
							{#if key === "queries" || history.some((sample) => sample[key as keyof Sample] > 0)}
								<polyline
									vector-effect="non-scaling-stroke"
									stroke-linejoin="round"
									fill="none"
									stroke-width="2"
									class={key === "queries"
										? "stroke-primary"
										: key === "intercepted"
											? "stroke-emerald-500"
											: "stroke-destructive"}
									points={points(history, key as keyof Sample, max)}
								/>
							{/if}
						{/each}
					</svg>
					{#if !history.some((sample) => sample.queries)}
						<p class="absolute inset-0 flex items-center justify-center text-sm text-muted-foreground">
							<span class="bg-card px-3 text-center">No queries in this window</span>
						</p>
					{/if}
					<div class="absolute inset-0 flex">
						{#each history as sample, i}
							<div
								class="flex-1 hover:bg-primary/10"
								title={Math.max(0, history.length - 1 - i) * traffic.bucket_seconds +
									"s ago · " +
									sample.queries +
									" queries · " +
									sample.intercepted +
									" intercepted · " +
									sample.failures +
									" failures"}
							></div>
						{/each}
					</div>
					<div class="absolute top-full mt-2 w-full flex justify-between text-xs text-muted-foreground">
						<span>10m ago</span><span>5m ago</span><span>Now</span>
					</div>
				</div>
			</div>
		</Card>
		<div class="grid lg:grid-cols-[1.4fr_1fr] gap-5">
			<Card class="panel min-w-0">
				<h2 class="section-title"><Cable />Interface health</h2>
				<p class="hint">
					Default route · {data.default_interface}{#if data.default_interface !== data.effective_interface}
						→ {data.effective_interface} (failover){/if}
				</p>
				{#each data.interfaces as iface}
					{const results = $derived(iface.probes.filter((s) => s.enabled && iface.hosts.includes(s.host)))}
					{const state = $derived(interfaceState(iface.enabled, iface.any_host, iface.hosts.length, results))}
					<div class="flex items-center justify-between border-t pt-4 gap-2">
						<div class="min-w-0">
							<p class="font-medium break-all">{iface.name}</p>
							{#each results as probe}
								<p title={probe.error ?? probe.host} class="hint truncate">
									{probe.host} · {probe.latency_ms === null ? "—" : probe.latency_ms.toFixed(1) + " ms"} ·
									{probe.packet_loss_percent.toFixed(1)}% loss
								</p>
							{/each}
						</div>
						<Badge
							variant={state === "Unhealthy" ? "destructive" : "secondary"}
							class={state === "Healthy"
								? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-400"
								: ""}
						>
							{state}
						</Badge>
					</div>
				{/each}
			</Card>
			<Card class="panel">
				<h2 class="section-title"><Layers />Routing policies</h2>
				<dl class="space-y-3">
					{#each policyRows(policies) as [label, count]}
						<div class="flex items-center justify-between gap-2 border-b pb-3 last:border-0 last:pb-0">
							<dt class="text-muted-foreground">{label}</dt>
							<dd class="font-semibold tabular-nums">{count.toLocaleString()}</dd>
						</div>
					{/each}
				</dl>
			</Card>
		</div>
	{:else if !error}<p role="status" class="hint">Loading dashboard…</p>{/if}
</div>
