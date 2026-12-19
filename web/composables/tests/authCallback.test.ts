import { describe, expect, it } from "vitest";
import { classifyAuthError } from "../authCallback";

/** Build an axios-like error carrying an HTTP response. */
function axiosLikeError(status: number): Error {
    return Object.assign(new Error(`HTTP ${status}`), {
        response: { status },
    });
}

describe("classifyAuthError", () => {
    it("classifies 4xx responses as invalid", () => {
        expect(classifyAuthError(axiosLikeError(400))).toBe("invalid");
        expect(classifyAuthError(axiosLikeError(401))).toBe("invalid");
        expect(classifyAuthError(axiosLikeError(403))).toBe("invalid");
        expect(classifyAuthError(axiosLikeError(404))).toBe("invalid");
        expect(classifyAuthError(axiosLikeError(499))).toBe("invalid");
    });

    it("classifies 5xx responses as transient", () => {
        expect(classifyAuthError(axiosLikeError(500))).toBe("transient");
        expect(classifyAuthError(axiosLikeError(502))).toBe("transient");
        expect(classifyAuthError(axiosLikeError(503))).toBe("transient");
    });

    it("classifies errors without a response as transient", () => {
        // Network errors and timeouts: axios leaves `response` undefined.
        expect(classifyAuthError(new Error("Network Error"))).toBe("transient");
        expect(
            classifyAuthError(
                Object.assign(new Error("timeout of 0ms exceeded"), {
                    code: "ECONNABORTED",
                }),
            ),
        ).toBe("transient");
        expect(classifyAuthError({})).toBe("transient");
        expect(classifyAuthError({ response: {} })).toBe("transient");
        expect(classifyAuthError({ response: null })).toBe("transient");
        expect(classifyAuthError({ response: { status: "403" } })).toBe(
            "transient",
        );
    });

    it("classifies non-error values as transient without throwing", () => {
        expect(classifyAuthError(null)).toBe("transient");
        expect(classifyAuthError(undefined)).toBe("transient");
        expect(classifyAuthError(42)).toBe("transient");
        expect(classifyAuthError("boom")).toBe("transient");
        expect(classifyAuthError(true)).toBe("transient");
    });
});
