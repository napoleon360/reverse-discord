<script lang="ts">
  import ServerList from "./components/ServerList.svelte";
  import ChannelList from "./components/ChannelList.svelte";
  import MessageList from "./components/MessageList.svelte";
  import MessageInput from "./components/MessageInput.svelte";
  import MemberList from "./components/MemberList.svelte";
  import VoicePanel from "./components/VoicePanel.svelte";
  import ScreenShare from "./components/ScreenShare.svelte";
  import Settings from "./components/Settings.svelte";
</script>

<main class="shell">
  <ServerList />
  <ChannelList />
  <section class="chat">
    <MessageList />
    <MessageInput />
  </section>
  <aside>
    <MemberList />
    <VoicePanel />
    <ScreenShare />
    <Settings />
  </aside>
</main>

<style>
  :global(body) {
    margin: 0;
    font-family: system-ui, sans-serif;
    background: #1e1f22;
    color: #f2f3f5;
  }
  .shell {
    display: grid;
    grid-template-columns: 72px 240px 1fr 240px;
    min-height: 100vh;
  }
  .chat {
    display: flex;
    flex-direction: column;
    border-left: 1px solid #2b2d31;
    border-right: 1px solid #2b2d31;
  }
</style>
