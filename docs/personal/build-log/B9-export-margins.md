# B9: board export follows print margins

- **Milestone:** B9, board export respects the print frame margins from B7 (PR 39).
- **What works:** On a print frame with margins, photos are cut off at the margin when exported (PDF or image), so the margin stays paper-coloured. Sides with no margin still bleed to the bleed edge. On a spread, each page only keeps the margin on its outer edges, none along the gutter. Digital frames are untouched.
- **What doesn't:** Not checked on a real board on the Mac yet. Trim marks and bleed behave as before. No CI on the fork; engine tests, fmt and clippy ran locally.
- **Next step:** Marcellus exports a print frame that has margins and looks at the PDF.
