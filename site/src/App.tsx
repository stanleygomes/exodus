import { Agents } from "./components/Agents";
import { Alive } from "./components/Alive";
import { StatusBar, TopBar } from "./components/Chrome";
import { Commands } from "./components/Commands";
import { Git } from "./components/Git";
import { Hero } from "./components/Hero";
import { Install } from "./components/Install";
import { Search } from "./components/Search";
import { Themes } from "./components/Themes";

export const App = () => (
  <>
    <TopBar />
    <main>
      <Hero />
      <Alive />
      <Agents />
      <Themes />
      <Git />
      <Search />
      <Commands />
      <Install />
    </main>
    <StatusBar />
  </>
);
