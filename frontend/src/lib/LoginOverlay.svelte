<script lang="ts">
import { auth } from "./auth_state.svelte";


let password = $state("");

let pending = $state(false);
let error = $state("");
async function handleSubmit() {
	if (!password || pending) return;
	pending = true;
	try {
		const response = await fetch("/api/config", { headers: { "X-Api-Key": password } });
		if (!response.ok) throw new Error(response.status === 401 ? "Invalid API key" : "Login failed");
		auth.setKey(password);
		window.location.reload();
	} catch (e) {
		error = e instanceof Error ? e.message : "Login failed";
	} finally {
		pending = false;
	}
}
</script>

{#if auth.needsLogin}
<div class="fixed inset-0 z-[100] bg-black/90 flex items-center justify-center p-4">
  <div class="bg-zinc-950 border border-zinc-800 p-8 w-full max-w-md space-y-6">
    <div class="text-center">
      <h2 class="text-2xl font-black tracking-tighter">Authentication required</h2>
    </div>

    {#if error}<p role="alert">{error}</p>{/if}
      <form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
      <div class="flex flex-col gap-1">
        <label for="pwd" class="text-xs font-bold text-zinc-400 uppercase">Enter password</label>
        <input 
          id="pwd"
          type="password" 
          bind:value={password}
          placeholder="Enter password"
          class="bg-zinc-900 border border-zinc-700 p-3 focus:outline-none focus:border-white transition-colors text-white"
          required
        />
      </div>
      <button 
        type="submit" disabled={pending}
        class="w-full bg-white text-black py-3 font-bold hover:bg-zinc-200 transition-colors uppercase tracking-widest"
      >
        Login
      </button>
    </form>
  </div>
</div>
{/if}
