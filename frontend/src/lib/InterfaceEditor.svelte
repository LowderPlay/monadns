<script lang="ts">
	import Plus from "@lucide/svelte/icons/plus";
	import X from "@lucide/svelte/icons/x";
	import { Button } from "$lib/components/ui/button";
	import { Input } from "$lib/components/ui/input";
	import { Switch } from "$lib/components/ui/switch";
	import { NativeSelect } from "$lib/components/ui/native-select";
	import FailoverOrder from "./FailoverOrder.svelte";
	import type { InterfaceConfig, InterfaceHealthStatus } from "./api";

	let {
		iface,
		interfaces,
		statuses,
		rename,
	}: {
		iface: InterfaceConfig;
		interfaces: InterfaceConfig[];
		statuses: InterfaceHealthStatus[];
		rename: (name: string) => void;
	} = $props();
	const id = $props.id();
</script>

<div class="border-t p-5 space-y-6">
	<div class="fields lg:grid-cols-3">
		<label class="field">
			Interface name
			<Input
				value={iface.name}
				maxlength={15}
				onchange={(e) => {
					rename(e.currentTarget.value.trim());
					e.currentTarget.value = iface.name;
				}}
			/>
		</label>
		<label class="field">Firewall mark<Input type="number" min="1" bind:value={iface.fwmark} /></label>
		<label class="field">
			Routing table ID<Input type="number" min="1" bind:value={iface.table_id} />
		</label>
		<label class="field">
			TCP MSS clamp<Input
				type="number"
				min="1"
				max="65535"
				placeholder="Disabled"
				bind:value={() => iface.tcp_mss_clamp, (value) => (iface.tcp_mss_clamp = value ?? null)}
			/>
		</label>
		<label class="field">
			IPv4 SNAT<Input bind:value={iface.ipv4_snat} placeholder="Masquerade" />
		</label>
		<label class="field">
			IPv6 SNAT<Input bind:value={iface.ipv6_snat} placeholder="Masquerade" />
		</label>
	</div>
	<div class="border-t pt-5 space-y-4">
		<div class="flex justify-between">
			<label for="{id}-health">Health checks</label>
			<Switch id="{id}-health" bind:checked={iface.health_check_enabled} />
		</div>
		{#if iface.health_check_enabled}
			<div class="flex items-center gap-3">
				<Switch id="{id}-any" bind:checked={iface.health_check_any_host} />
				<label for="{id}-any">Accept any healthy host</label>
			</div>
			<div class="fields">
				<label class="field">
					Latency limit (ms)<Input
						type="number"
						min="0"
						bind:value={iface.health_check_latency_threshold_ms}
					/>
				</label>
				<label class="field">
					Packet loss limit (%)<Input
						type="number"
						min="0"
						max="100"
						bind:value={iface.health_check_packet_loss_threshold_percent}
					/>
				</label>
			</div>
			<div class="flex items-center justify-between">
				<h3 class="font-medium">Probe hosts</h3>
				<Button variant="outline" onclick={() => iface.health_check_hosts.push("")}>
					<Plus />Add host
				</Button>
			</div>
			{#each iface.health_check_hosts as host, i}
				{const result = $derived(statuses.find((s) => s.host === host))}
				<div class="space-y-2">
					<div class="flex gap-2 items-center">
						<Input
							aria-label="Probe host {i + 1}"
							bind:value={iface.health_check_hosts[i]}
							placeholder="IP address"
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label="Remove host {i + 1}"
							onclick={() => iface.health_check_hosts.splice(i, 1)}
						>
							<X />
						</Button>
					</div>
					{#if result}
						<p class="hint break-words">
							{result.healthy ? "Healthy" : "Unhealthy"} · {result.latency_ms?.toFixed(1) ?? "—"} ms · {result.packet_loss_percent.toFixed(
								1,
							)}% loss ·
							{result.updated_at_ms ? new Date(result.updated_at_ms).toLocaleTimeString() : "Pending"}
							{result.error ?? ""}
						</p>
					{/if}
				</div>
			{/each}
		{/if}
	</div>
	<div class="border-t pt-5 space-y-4">
		<div class="field">
			<label for="{id}-mode">Failover mode</label>
			<NativeSelect id="{id}-mode" bind:value={iface.failover_mode}>
				<option value="global">Use global order</option>
				<option value="disabled">No failover</option>
				<option value="custom">Custom order</option>
			</NativeSelect>
		</div>
		{#if iface.failover_mode === "custom"}
			<FailoverOrder bind:order={iface.failover_interfaces} {interfaces} />
		{/if}
	</div>
</div>
