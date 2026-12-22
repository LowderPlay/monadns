<script lang="ts">
	import { api, type GeoSource } from "./api";
	import ListManager from "./ListManager.svelte";
	import * as Table from "$lib/components/ui/table";
	import { NativeSelect } from "$lib/components/ui/native-select";

	const initialNewEntity: GeoSource = {
		url: "",
		type: "geosite",
		update_interval_seconds: 86400,
		last_updated: null,
	};
</script>

<ListManager
	title="Geo source"
	addLabel="Add source"
	emptyMessage="No geo sources configured."
	fetchData={api.geoSources.all}
	addEntity={api.geoSources.save}
	removeEntity={api.geoSources.remove}
	syncEntity={api.geoSources.sync}
	{initialNewEntity}
	showInterface={false}
>
	{#snippet extraFields({ entity })}
		<div class="field">
			<label for="source-type">Type</label>
			<NativeSelect id="source-type" bind:value={entity.type}>
				<option value="geosite">GeoSite</option>
				<option value="geoip">GeoIP</option>
			</NativeSelect>
		</div>
	{/snippet}
	{#snippet extraHeaders()}<Table.Head>Type</Table.Head>{/snippet}
	{#snippet extraCells({ entity })}<Table.Cell>
			{entity.type === "geoip" ? "GeoIP" : "GeoSite"}
		</Table.Cell>{/snippet}
</ListManager>
