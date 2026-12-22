<script lang="ts">
	import type { Config } from "./api";
	import { NativeSelect } from "$lib/components/ui/native-select";

	interface Props {
		config: Config | null;
		value: string | null;
		onchange: (value: string | null) => void | Promise<void>;
		id?: string;
		showLabel?: boolean;
		compact?: boolean;
		disabled?: boolean;
	}

	let {
		config,
		value,
		onchange,
		id = "interface_select",
		showLabel = true,
		compact = false,
		disabled = false,
	}: Props = $props();
	function handleChange(e: Event) {
		const val = (e.target as HTMLSelectElement).value;
		void onchange(val === "default" ? null : val);
	}
</script>

<div class="field min-w-36">
	{#if showLabel}<label for={id}>Interface</label>{/if}
	<NativeSelect
		{id}
		aria-label="Interface"
		size={compact ? "sm" : "default"}
		value={value ?? "default"}
		onchange={handleChange}
		{disabled}
	>
		<option value="default">Default ({config?.default_interface ?? "…"})</option>
		{#each config?.interfaces ?? [] as iface}<option value={iface.name}>{iface.name}</option>{/each}
	</NativeSelect>
</div>
