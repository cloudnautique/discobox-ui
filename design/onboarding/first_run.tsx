import { Btn, C, Card, Label, P, Pill, Sidebar, T, Tile, Window } from "./kit";

export function firstRun() {
  return (
    <Window>
      <Sidebar nav={[
        { glyph: "H", title: "Home", selected: true },
        { glyph: "M", title: "Managers", dim: true },
        { glyph: "I", title: "Inbox", dim: true },
        { glyph: "B", title: "Boxes", dim: true },
        { glyph: "K", title: "Credentials", dim: true },
      ]} />
      <col grow={1} h="full" fill={C.canvas} center>
        <col w={760} gap={24}>
          <col gap={6}>
            <Label>Connected to studio-mac</Label>
            <text {...T.display}>Set up your first manager</text>
            <P style={T.bodySecondary}>A manager is a box that keeps running. It watches a repository, runs the jobs you give it, and reports back.</P>
          </col>
          <row gap={12}>
            <Card grow={1} accent>
              <Tile accent>R</Tile>
              <text {...T.headline}>Start from a repo</text>
              <P>Point it at a GitHub repository. Its first job reads the repo and reports back.</P>
              <Btn kind="primary">Choose a repo</Btn>
            </Card>
            <Card grow={1}>
              <Tile>+</Tile>
              <text {...T.headline}>Start without a repo</text>
              <P>Create the manager now and add a repo later.</P>
              <Btn>Create empty manager</Btn>
            </Card>
            <Card grow={1} fill={C.canvas}>
              <row gap={8} align="center"><Tile>C</Tile><Pill>Coming soon</Pill></row>
              <text {...T.headline} color={C.ink2}>Set it up with Claude</text>
              <P>Add the Discobox MCP server and Claude walks you through it.</P>
              <Btn kind="disabled">Not available yet</Btn>
            </Card>
          </row>
        </col>
      </col>
    </Window>
  );
}
