import { describe, expect, it } from "vitest";
import { sanitizeDetailHtml } from "../sanitize";

describe("sanitizeDetailHtml", () => {
    it("returns an empty string for empty input", () => {
        expect(sanitizeDetailHtml(null)).toBe("");
        expect(sanitizeDetailHtml(undefined)).toBe("");
        expect(sanitizeDetailHtml("")).toBe("");
    });

    it("strips scripts and inline event handlers but keeps content", () => {
        const result = sanitizeDetailHtml(
            '<script>alert(1)</script><p onclick="alert(2)">keep</p>' +
                '<img src="/api/image/abc" onerror="alert(3)">',
        );

        expect(result).not.toContain("script");
        expect(result).not.toContain("onclick");
        expect(result).not.toContain("onerror");
        expect(result).toContain("<p>keep</p>");
        expect(result).toContain("<img");
    });

    it("keeps the editor's rich html", () => {
        const result = sanitizeDetailHtml(
            '<div class="note" style="color: red">text</div>' +
                '<iframe src="https://www.youtube.com/embed/abc" ' +
                'allow="accelerometer; autoplay" allowfullscreen ' +
                'frameborder="0" scrolling="no"></iframe>',
        );

        expect(result).toContain('<div class="note" style="color: red">');
        expect(result).toContain('src="https://www.youtube.com/embed/abc"');
        expect(result).toContain("allow=");
        expect(result).toContain("allowfullscreen");
        expect(result).toContain('frameborder="0"');
        expect(result).toContain('scrolling="no"');
    });

    it("drops an iframe from a host the editor does not generate", () => {
        const result = sanitizeDetailHtml(
            '<iframe src="https://evil.example/embed"></iframe>',
        );

        expect(result).not.toContain("evil.example");
        expect(result).not.toContain("<iframe");
    });

    it("drops an iframe with a javascript: src", () => {
        const result = sanitizeDetailHtml(
            '<iframe src="javascript:alert(1)"></iframe>',
        );

        expect(result).not.toContain("javascript");
        expect(result).not.toContain("<iframe");
    });

    it("hardens links that open a new tab", () => {
        const result = sanitizeDetailHtml(
            '<a href="https://example.com" target="_blank">link</a>',
        );

        expect(result).toContain('rel="noopener noreferrer"');
        expect(result).toContain('target="_blank"');
    });

    it("preserves a relative image path", () => {
        const result = sanitizeDetailHtml('<img src="/api/image/abc">');

        expect(result).toContain('src="/api/image/abc"');
    });
});
