import { test } from "node:test";
import assert from "node:assert/strict";
import { exportBookmarks, parseBookmarks } from "./bookmarks.ts";

test("reads folders and web links from an exported file", () => {
  const file = `<DL><p><DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Bar</H3><DL><p>
    <DT><A HREF="https://a.example/?x=1&amp;y=2">A &amp; B</A>
    <DT><H3>Work</H3><DL><p><DT><A HREF="https://w.example">W</A></DL><p>
    <DT><A HREF="javascript:alert(1)">bad</A></DL><p><DT><A HREF="http://c.example">C</A></DL>`;
  assert.deepEqual(parseBookmarks(file), [
    { url: "https://a.example/?x=1&y=2", title: "A & B" },
    { url: "https://w.example", title: "W", folder: "Work" },
    { url: "http://c.example", title: "C" },
  ]);
});

test("keeps the icon a browser wrote into the file", () => {
  const icon = "data:image/png;base64,iVBORw0KGgo=";
  const [b] = parseBookmarks(`<DL><A HREF="https://a.com/" ADD_DATE="1" ICON="${icon}">A</A></DL>`);
  assert.equal(b.url, "https://a.com/");
  assert.equal(b.icon, icon);
  const [c] = parseBookmarks('<DL><A ICON="javascript:x" HREF="https://c.com/">C</A></DL>');
  assert.equal(c.icon, undefined);
});

test("what is exported can be imported again", () => {
  const list = [
    { title: 'A & "B" <c>', url: "https://a.com/?x=1&y=2" },
    { title: "Work", url: "https://w.com/", folder: "Job", icon: "data:image/png;base64,iVBORw0KGgo=" },
  ];
  const back = parseBookmarks(exportBookmarks(list));
  assert.deepEqual(back.map((b) => [b.title, b.url, b.folder, b.icon]), list.map((b) => [b.title, b.url, b.folder, b.icon]));
});

test("reads numbered characters and names split over lines", () => {
  const [b] = parseBookmarks('<DT><A HREF="https://a.example/">It&#8217;s\n&#x1F600; &#0;</A>');
  assert.equal(b.title, "It’s\n😀 &#0;");
});
