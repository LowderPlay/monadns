<script lang="ts">
	import { interfaceState } from "./interfaceState";
	import { onMount } from "svelte";
	import Activity from "@lucide/svelte/icons/activity";
	import ArrowRight from "@lucide/svelte/icons/arrow-right";
	import Cable from "@lucide/svelte/icons/cable";
	import ChevronDown from "@lucide/svelte/icons/chevron-down";
	import Download from "@lucide/svelte/icons/download";
	import Globe from "@lucide/svelte/icons/globe";
	import LockKeyhole from "@lucide/svelte/icons/lock-keyhole";
	import Plus from "@lucide/svelte/icons/plus";
	import Save from "@lucide/svelte/icons/save";
	import Trash2 from "@lucide/svelte/icons/trash-2";
	import Timer from "@lucide/svelte/icons/timer";
	import X from "@lucide/svelte/icons/x";
	import { Button } from "$lib/components/ui/button";
	import { Card } from "$lib/components/ui/card";
	import { Badge } from "$lib/components/ui/badge";
	import { Input } from "$lib/components/ui/input";
	import { Switch } from "$lib/components/ui/switch";
	import { NativeSelect } from "$lib/components/ui/native-select";
	import * as Tabs from "$lib/components/ui/tabs";
	import FailoverOrder from "./FailoverOrder.svelte";
	import InterfaceEditor from "./InterfaceEditor.svelte";
	import {
		api,
		type Config,
		type InterfaceConfig,
		type InterfaceHealthStatus,
		type ResolverProtocol,
		type UpstreamResolverConfig,
	} from "./api";
	import { toast } from "./toast_state.svelte";

	let {
		dirty = $bindable(false),
		tab,
		onTabChange,
	}: {
		dirty?: boolean;
		tab: string;
		onTabChange: (tab: string) => void;
	} = $props();
	let saved = $state("");
	$effect(() => {
		dirty = !!config && JSON.stringify(config) !== saved;
	});

	let config = $state<Config | null>(null);
	let saving = $state(false);
	let loadError = $state("");
	let interfaceHealth = $state<InterfaceHealthStatus[]>([]);
	let healthError = $state<string | null>(null);
	let expandedInterfaces = $state<boolean[]>([]);

	async function loadInterfaceHealth() {
		try {
			interfaceHealth = await api.getInterfaceHealth();
			healthError = null;
		} catch (e) {
			healthError = e instanceof Error ? e.message : String(e);
		}
	}

	onMount(() => {
		void (async () => {
			try {
				config = await api.getConfig();
				saved = JSON.stringify(config);
				await loadInterfaceHealth();
			} catch (e) {
				loadError = "Failed to load config: " + (e instanceof Error ? e.message : String(e));
			}
		})();

		const interval = window.setInterval(loadInterfaceHealth, 5000);
		return () => window.clearInterval(interval);
	});

	async function save() {
		if (!config) return;

		for (const iface of config.interfaces) {
			if (iface.ipv4_snat?.trim() === "") {
				iface.ipv4_snat = null;
			}
			if (iface.ipv6_snat?.trim() === "") {
				iface.ipv6_snat = null;
			}
			iface.health_check_hosts = iface.health_check_hosts.map((host) => host.trim()).filter(Boolean);
			iface.failover_interfaces = iface.failover_interfaces.filter(Boolean);
			if (iface.health_check_enabled && iface.health_check_hosts.length === 0) {
				toast.error(`At least one health check host is required for ${iface.name}`);
				return;
			}
		}
		config.failover_interfaces = config.failover_interfaces.filter(Boolean);

		if (config.upstream_resolver.type === "Custom") {
			if (config.upstream_resolver.nameservers.length === 0) {
				toast.error("At least one nameserver is required for Custom configuration");
				return;
			}
			for (const ns of config.upstream_resolver.nameservers) {
				if (!ns.addr) {
					toast.error("Nameserver address cannot be empty");
					return;
				}
			}
		}

		saving = true;
		try {
			const snapshot = $state.snapshot(config);
			await api.patchConfig(snapshot);
			saved = JSON.stringify(snapshot);
			toast.success("Configuration saved successfully");
		} catch (e) {
			toast.error(`Failed to save config: ${e instanceof Error ? e.message : String(e)}`);
		} finally {
			saving = false;
		}
	}

	const resolverPresets: Record<UpstreamResolverConfig["type"], string> = {
		Quad9Https: "Quad9 DoH",
		CloudflareHttps: "Cloudflare DoH",
		GoogleHttps: "Google DoH",
		Custom: "Custom",
	};
	const protocols: ResolverProtocol[] = ["Plain", "Tls", "Https"];

	function addNameserver() {
		if (config && config.upstream_resolver.type === "Custom") {
			config.upstream_resolver.nameservers = [
				...config.upstream_resolver.nameservers,
				{ addr: "", protocol: "Plain", tls_dns_name: null },
			];
		}
	}

	function removeNameserver(index: number) {
		if (config && config.upstream_resolver.type === "Custom") {
			config.upstream_resolver.nameservers = config.upstream_resolver.nameservers.filter(
				(_, i) => i !== index,
			);
		}
	}

	function addInterface() {
		if (config) {
			const nextFwmark = Math.max(0, ...config.interfaces.map((i) => i.fwmark)) + 1;
			const nextTable = Math.max(0, ...config.interfaces.map((i) => i.table_id)) + 1;
			let suffix = 0;
			while (config.interfaces.some((i) => i.name === "new" + suffix)) suffix++;
			const name = "new" + suffix;
			config.interfaces = [
				...config.interfaces,
				{
					name,
					fwmark: nextFwmark,
					table_id: nextTable,
					tcp_mss_clamp: 1280,
					ipv4_snat: null,
					ipv6_snat: null,
					health_check_enabled: true,
					health_check_any_host: false,
					health_check_hosts: ["1.1.1.1", "2606:4700:4700::1111"],
					health_check_latency_threshold_ms: 500,
					health_check_packet_loss_threshold_percent: 50,
					failover_mode: "global",
					failover_interfaces: [],
				},
			];
			config.failover_interfaces = [...config.failover_interfaces, name];
			expandedInterfaces[config.interfaces.length - 1] = true;
		}
	}

	function removeInterface(index: number) {
		if (config && config.interfaces.length > 1) {
			const ifaceName = config.interfaces[index].name;
			config.interfaces = config.interfaces.filter((_, i) => i !== index);
			expandedInterfaces.splice(index, 1);
			if (config.default_interface === ifaceName) {
				config.default_interface = config.interfaces[0].name;
			}
			config.failover_interfaces = config.failover_interfaces.filter((name) => name !== ifaceName);
			for (const iface of config.interfaces) {
				iface.failover_interfaces = iface.failover_interfaces.filter((name) => name !== ifaceName);
			}
		} else {
			toast.error("At least one interface is required");
		}
	}

	function renameInterface(index: number, name: string) {
		if (!config) return;
		const previous = config.interfaces[index].name;
		if (!name || config.interfaces.some((item, i) => i !== index && item.name === name)) {
			toast.error("Choose a unique, nonempty interface name");
			return;
		}
		const replace = (value: string) => (value === previous ? name : value);
		config.interfaces[index].name = name;
		config.default_interface = replace(config.default_interface);
		config.failover_interfaces = config.failover_interfaces.map(replace);
		for (const iface of config.interfaces)
			iface.failover_interfaces = iface.failover_interfaces.map(replace);
	}

	function handleResolverChange(e: Event) {
		const type = (e.target as HTMLSelectElement).value as UpstreamResolverConfig["type"];
		if (config) {
			if (type === "Custom") {
				config.upstream_resolver = {
					type: "Custom",
					nameservers: [{ addr: "", protocol: "Plain", tls_dns_name: null }],
				};
			} else {
				config.upstream_resolver = { type } as UpstreamResolverConfig;
			}
		}
	}
</script>

<div class="page-heading mb-6 sticky top-0 z-10 bg-background/95 backdrop-blur-md py-3 -mt-3">
	<div>
		<h1>Settings</h1>
		<p class="text-muted-foreground mt-1">Manage DNS resolution, routing and failover.</p>
	</div>
	<div class="flex items-center gap-3">
		{#if dirty}<span class="hint">Unsaved changes</span>{/if}
		<Button size="lg" class="px-4" onclick={save} disabled={!config || saving}>
			<Save />{saving ? "Saving…" : "Save changes"}
		</Button>
	</div>
</div>

{#if config}
	{#snippet interfaces(settings: Config, edit: boolean)}
		<Card class="gap-0 py-0 ring-border">
			<div class="flex items-center justify-between gap-2 p-5">
				<h2 class="section-title"><Activity />{edit ? "Network interfaces" : "Interface health"}</h2>
				{#if edit}
					<Button variant="outline" onclick={addInterface}><Plus />Add interface</Button>
				{:else}
					<Button
						variant="ghost"
						size="sm"
						class="text-primary"
						onclick={() => onTabChange("interfaces")}
					>
						Manage<ArrowRight />
					</Button>
				{/if}
			</div>
			{#if healthError}<p class="px-5 pb-3 text-destructive" role="alert">{healthError}</p>{/if}
			{#each settings.interfaces as iface, i}
				{const statuses = $derived(interfaceHealth.filter(
					(s) => s.interface === iface.name && s.enabled && iface.health_check_hosts.includes(s.host),
				))}
				{const status = $derived(interfaceState(
					iface.health_check_enabled,
					iface.health_check_any_host,
					iface.health_check_hosts.length,
					statuses,
					!!healthError,
				))}
				<div class="border-t flex items-center px-5">
					<button
						class="min-w-0 flex-1 flex gap-2 sm:gap-3 items-center py-4 text-left"
						aria-expanded={edit && !!expandedInterfaces[i]}
						onclick={() => {
							expandedInterfaces[i] = !edit || !expandedInterfaces[i];
							onTabChange("interfaces");
						}}
					>
						<Cable class="hidden sm:block size-4 text-muted-foreground shrink-0" />
						<span class="min-w-0 flex flex-col sm:flex-row sm:items-center gap-1 sm:gap-3">
							<span class="font-medium truncate">{iface.name}</span>
							{#if iface.name === settings.default_interface}
								<Badge variant="secondary">Default</Badge>
							{/if}
						</span>
						<span
							class="ml-auto hidden sm:inline text-xs text-muted-foreground tabular-nums truncate max-w-[42%]"
						>
							{#if !edit && !healthError && iface.health_check_enabled && statuses.length}
								{statuses
									.map((s) => (s.latency_ms === null ? "—" : s.latency_ms.toFixed(1) + " ms"))
									.join("  /  ")}
							{:else if edit}Mark {iface.fwmark} · Table {iface.table_id}{/if}
						</span>
						<Badge
							variant="secondary"
							class="ml-auto sm:ml-0 {status === 'Healthy'
								? 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-400'
								: status === 'Unhealthy'
									? 'bg-destructive/10 text-destructive'
									: 'text-muted-foreground'}"
						>
							<span class="size-1.5 rounded-full bg-current"></span>{status}
						</Badge>
						{#if edit}<ChevronDown class="size-4 {expandedInterfaces[i] ? 'rotate-180' : ''}" />{/if}
					</button>
					{#if edit}<Button
							class="danger ml-2"
							size="icon"
							variant="ghost"
							aria-label="Remove {iface.name}"
							disabled={settings.interfaces.length === 1}
							onclick={() => removeInterface(i)}
						>
							<Trash2 />
						</Button>{/if}
				</div>
				{#if edit && expandedInterfaces[i]}
					<InterfaceEditor
						{iface}
						interfaces={settings.interfaces}
						{statuses}
						rename={(name) => renameInterface(i, name)}
					/>
				{/if}
			{/each}
		</Card>
	{/snippet}
	<Tabs.Root value={tab} onValueChange={onTabChange} class="gap-6">
		<Tabs.List class="group-data-horizontal/tabs:h-9 max-w-full">
			<Tabs.Trigger value="general" class="sm:px-4">General</Tabs.Trigger>
			<Tabs.Trigger value="interfaces" class="sm:px-4">Interfaces</Tabs.Trigger>
			<Tabs.Trigger value="failover" class="sm:px-4">Failover</Tabs.Trigger>
		</Tabs.List>
		<Tabs.Content value="general" class="space-y-5">
			<Card class="panel">
				<h2 class="section-title"><Globe />DNS resolver</h2>
				<div class="fields">
					<div class="field">
						<label for="upstream">Upstream DNS</label>
						<NativeSelect
							id="upstream"
							value={config.upstream_resolver.type}
							onchange={handleResolverChange}
						>
							{#each Object.entries(resolverPresets) as [key, name]}<option value={key}>
									{name}
								</option>{/each}
						</NativeSelect>
					</div>
					<div class="field">
						<label for="default">Default interface</label>
						<NativeSelect id="default" bind:value={config.default_interface}>
							{#each config.interfaces as iface}<option value={iface.name}>{iface.name}</option>{/each}
						</NativeSelect>
					</div>
				</div>
				<div class="field">
					<label for="dns-routing-mode">Upstream DNS routing</label>
					<NativeSelect id="dns-routing-mode" bind:value={config.dns_routing_mode}>
						<option value="system">System routing</option>
						<option value="default_interface">Default interface</option>
						<option value="follow_policy">Follow domain policy</option>
						<option value="follow_policy_or_system">Follow domain policy or use system routing</option>
					</NativeSelect>
					<p class="hint">
						{#if config.dns_routing_mode === "system"}
							The operating system routes upstream queries. Use this for a local DNS server.
						{:else}
							{#if config.dns_routing_mode === "default_interface"}
								All queries use the default interface.
							{:else}
								Queries follow the matching domain rule or list, including rules set to Default.
								Unmatched names use {config.dns_routing_mode === "follow_policy_or_system"
									? "system routing"
									: "the default interface"}.
							{/if}
							Failover applies to selected interfaces. Each must be able to reach the upstream server.
						{/if}
					</p>
				</div>
				{#if config.upstream_resolver.type === "Custom"}
					<div class="flex items-center justify-between gap-2">
						<h3 class="font-medium">Nameservers</h3>
						<Button variant="outline" onclick={addNameserver}><Plus />Add nameserver</Button>
					</div>
					{#each config.upstream_resolver.nameservers as ns, i}
						<div class="flex flex-wrap gap-3 items-end">
							<div class="field">
								<label for="protocol-{i}">Protocol</label>
								<NativeSelect id="protocol-{i}" bind:value={ns.protocol}>
									{#each protocols as p}<option value={p}>{p}</option>{/each}
								</NativeSelect>
							</div>
							<label class="field flex-1 min-w-36">
								Address (IP or IP:port)<Input bind:value={ns.addr} placeholder="1.1.1.1" />
							</label>
							{#if ns.protocol !== "Plain"}<label class="field flex-1 min-w-36">
									TLS hostname<Input bind:value={ns.tls_dns_name} placeholder="cloudflare-dns.com" />
								</label>{/if}
							<Button
								size="icon-lg"
								variant="ghost"
								aria-label="Remove nameserver {i + 1}"
								onclick={() => removeNameserver(i)}
							>
								<X />
							</Button>
						</div>
					{/each}
				{/if}
				<div class="border-t pt-5 space-y-3">
					<div class="fields">
						<label class="field">
							Fake IPv4 subnet<Input
								class="font-mono text-muted-foreground"
								readonly
								value={config.ipv4_subnet}
							/>
						</label>
						<label class="field">
							Fake IPv6 subnet<Input
								class="font-mono text-muted-foreground"
								readonly
								value={config.ipv6_subnet}
							/>
						</label>
					</div>
					<p class="hint flex gap-2">
						<LockKeyhole class="size-3.5 mt-0.5 shrink-0" />Edit config.toml and restart the resolver to
						change these subnets.
					</p>
				</div>
			</Card>
			{@render interfaces(config, false)}
			<Card class="panel">
				<div class="flex items-center justify-between gap-4">
					<div>
						<h2 class="section-title">
							<Download /><label class="text-base font-semibold" for="export">Public rule export</label>
						</h2>
						<p class="hint mt-1.5">
							Allow anyone to download active domain and IP rules without signing in.
						</p>
					</div>
					<Switch id="export" bind:checked={config.export_enabled} />
				</div>
				{#if config.export_enabled}
					<div class="flex gap-3">
						{#each ["domains", "ips"] as name}<Button
								variant="outline"
								href="/api/export/{name}.lst"
								download
							>
								<Download />{name}.lst
							</Button>{/each}
					</div>
				{/if}
			</Card>
		</Tabs.Content>
		<Tabs.Content value="interfaces">{@render interfaces(config, true)}</Tabs.Content>
		<Tabs.Content value="failover" class="space-y-5">
			<Card class="panel">
				<h2 class="section-title"><Timer />Health check timing</h2>
				<div class="fields">
					<label class="field">
						Check interval (seconds)<Input
							type="number"
							min="1"
							bind:value={config.health_check_interval_seconds}
						/>
					</label>
					<label class="field">
						Timeout (seconds)<Input
							type="number"
							min="1"
							bind:value={config.health_check_timeout_seconds}
						/>
					</label>
					<label class="field">
						Pings per check<Input type="number" min="1" bind:value={config.health_check_ping_count} />
					</label>
					<label class="field">
						Recovery delay (seconds)<Input
							type="number"
							min="0"
							bind:value={config.failover_recovery_delay_seconds}
						/>
					</label>
				</div>
			</Card>
			<Card class="panel">
				<FailoverOrder bind:order={config.failover_interfaces} interfaces={config.interfaces} />
			</Card>
		</Tabs.Content>
	</Tabs.Root>
{:else if loadError}
	<p class="text-destructive mb-3" role="alert">{loadError}</p>
	<Button variant="outline" onclick={() => location.reload()}>Retry</Button>
{:else}
	<p role="status" class="hint">Loading settings…</p>
{/if}
