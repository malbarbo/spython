//! The functions of `math`.

use indoc::{formatdoc, indoc};

use super::{path, run, same_as_cpython, stops_at_the_int_limit, succeeds_as_cpython, unsupported};

#[test]
fn floor_ceil_and_trunc_follow_python() {
    same_as_cpython(
        "floor_ceil_and_trunc_follow_python",
        indoc! {"
            import math
            import math as m
            from math import floor, ceil as c, trunc

            x = 0
            while x < 9:
                v = 0.0
                if x == 0:
                    v = 2.5
                elif x == 1:
                    v = -2.5
                elif x == 2:
                    v = 2.0
                elif x == 3:
                    v = -0.0
                elif x == 4:
                    v = 0.1
                elif x == 5:
                    v = -0.1
                elif x == 6:
                    v = 1e-300
                elif x == 7:
                    v = -1073741823.5
                else:
                    v = 1073741822.5
                print(math.floor(v), m.ceil(v), trunc(v), floor(v), c(v), math.trunc(v))
                x += 1
            print(math.floor(7), math.ceil(-7), math.trunc(1073741823))
        "},
    );
}

#[test]
fn floor_ceil_and_trunc_of_nan_raise_value_error() {
    for function in ["floor", "ceil", "trunc"] {
        let name = format!("{function}_of_nan_raises_value_error");
        same_as_cpython(
            &name,
            &formatdoc! {"
                import math

                inf = 1e308 * 10.0
                print(math.{function}(inf - inf))
            "},
        );
    }
}

#[test]
fn floor_ceil_and_trunc_of_an_infinity_raise_overflow_error() {
    for function in ["floor", "ceil", "trunc"] {
        let name = format!("{function}_of_an_infinity_raises_overflow_error");
        same_as_cpython(
            &name,
            &formatdoc! {"
                import math

                inf = 1e308 * 10.0
                print(math.{function}(-inf))
            "},
        );
    }
}

/// `1073741823.5` goes up to `1073741824`, one past the greatest `int`.
#[test]
fn ceil_of_a_float_outside_31_bits_raises_overflow_error() {
    let name = "ceil_of_a_float_outside_31_bits_raises_overflow_error";
    let output = run(
        name,
        indoc! {"
            import math

            print(math.ceil(1073741823.5))
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{}\", line 3, in <module>\n    \
             print(math.ceil(1073741823.5))\n          ~~~~~~~~~^^^^^^^^^^^^^^\n\
             OverflowError: cannot convert float to an int of spython, \
             which goes from -1073741824 to 1073741823\n",
            path(name, "py").display(),
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

#[test]
fn a_function_of_math_before_the_import_raises_name_error() {
    for (name, call, import) in [
        (
            "a_function_of_math_before_the_import_raises_name_error",
            "math.floor",
            "import math",
        ),
        (
            "a_function_from_math_before_the_import_raises_name_error",
            "floor",
            "from math import floor",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def f() -> int:
                    return {call}(1.5)

                print(f())
                {import}
                print(f())
            "},
        );
    }
}

#[test]
fn math_outside_what_the_compiler_covers_has_its_own_message() {
    assert_eq!(
        unsupported(indoc! {"
            import math

            print(math.__name__)
        "}),
        "this name of math"
    );
}

#[test]
fn the_constants_of_math_follow_python() {
    same_as_cpython(
        "the_constants_of_math_follow_python",
        indoc! {"
            import math
            from math import pi, e as euler, inf, nan

            print(math.pi, math.e, math.tau, math.inf, -math.inf, math.nan)
            print(pi, euler, inf, nan, pi == math.pi, nan == nan, inf > 1e308)
        "},
    );
}

#[test]
fn a_constant_of_math_before_the_import_raises_name_error() {
    same_as_cpython(
        "a_constant_of_math_before_the_import_raises_name_error",
        indoc! {"
            def f() -> float:
                return pi

            print(f())
            from math import pi
        "},
    );
}

#[test]
fn sqrt_follows_python() {
    same_as_cpython(
        "sqrt_follows_python",
        indoc! {"
            import math

            inf = 1e308 * 10.0
            print(math.sqrt(2.0), math.sqrt(4.0), math.sqrt(1073741823.0))
            print(math.sqrt(0.0), math.sqrt(-0.0), math.sqrt(5e-324), math.sqrt(1.7e308))
            print(math.sqrt(inf), math.sqrt(inf - inf))
        "},
    );
}

#[test]
fn fabs_and_copysign_follow_python() {
    same_as_cpython(
        "fabs_and_copysign_follow_python",
        indoc! {"
            import math
            from math import copysign

            inf = 1e308 * 10.0
            print(math.fabs(-3.0), math.fabs(2.5), math.fabs(-0.0), math.fabs(-inf))
            print(math.fabs(inf - inf), copysign(1.0, -0.0), copysign(-2.5, 3.0))
            print(copysign(inf, -1.0), copysign(0.0, -inf), copysign(-1.0, inf - inf))
        "},
    );
}

#[test]
fn fmod_follows_python() {
    same_as_cpython(
        "fmod_follows_python",
        indoc! {"
            import math
            from math import fmod

            inf = 1e308 * 10.0
            print(fmod(7.0, 3.0), fmod(-7.0, 3.0), fmod(7.5, -2.0), fmod(-0.0, 2.0))
            print(fmod(1e308, 3.3), fmod(5e-324, 1e-320), fmod(0.3, 0.1), math.fmod(3.0, inf))
            print(fmod(-3.0, -inf), fmod(inf - inf, 0.0), fmod(1.0, inf - inf))
        "},
    );
}

#[test]
fn fmod_raises_as_in_python() {
    for (name, call) in [
        ("fmod_by_0_raises_value_error", "math.fmod(1.0, 0.0)"),
        ("fmod_by_minus_0_raises_value_error", "math.fmod(2.5, -0.0)"),
        (
            "fmod_of_an_infinity_raises_value_error",
            "math.fmod(-1e308 * 10.0, 2.0)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn gcd_follows_python() {
    same_as_cpython(
        "gcd_follows_python",
        indoc! {"
            import math
            from math import gcd

            print(gcd(), gcd(-4), gcd(0), gcd(12, 18), gcd(-12, 18), gcd(0, -7), gcd(0, 0))
            print(gcd(1073741823, 1073741822), gcd(-1073741824, 6))
            print(gcd(12, 18, 8), math.gcd(-1073741824, 0, 3), gcd(-1073741824, -1073741824, 6))
            print(gcd(536870912, 1048576, 33554432))
        "},
    );
}

/// The `gcd` of the least `int` and 0 is one past the greatest `int`.
#[test]
fn gcd_that_does_not_fit_stops_the_program() {
    stops_at_the_int_limit(
        "gcd_that_does_not_fit_stops_the_program",
        indoc! {"
            import math

            print(math.gcd(-1073741824, 0))
        "},
        "",
        3,
        "    print(math.gcd(-1073741824, 0))\n          ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        "1073741824",
    );
}

#[test]
fn factorial_follows_python() {
    same_as_cpython(
        "factorial_follows_python",
        indoc! {"
            import math
            from math import factorial

            print(factorial(0), factorial(1), factorial(5), math.factorial(12))
        "},
    );
}

#[test]
fn factorial_of_a_negative_int_raises_value_error() {
    same_as_cpython(
        "factorial_of_a_negative_int_raises_value_error",
        indoc! {"
            import math

            print(math.factorial(-1))
        "},
    );
}

/// `13!` is the least factorial that does not fit in an `int`. CPython
/// takes `perm(n)` to `factorial(n)`.
#[test]
fn factorial_that_does_not_fit_raises_overflow_error() {
    for (func, n) in [
        ("factorial", "13"),
        ("factorial", "1073741823"),
        ("perm", "13"),
    ] {
        let name = format!("{func}_of_{n}_raises_overflow_error");
        let output = run(
            &name,
            &formatdoc! {"
                import math

                print(math.{func}({n}))
            "},
        );
        let tildes = "~".repeat(func.len() + 5);
        let carets = "^".repeat(n.len() + 2);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "Traceback (most recent call last):\n  \
                 File \"{}\", line 3, in <module>\n    \
                 print(math.{func}({n}))\n          {tildes}{carets}\n\
                 OverflowError: factorial() argument should not exceed 12\n",
                path(&name, "py").display(),
            ),
            "stderr"
        );
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

#[test]
fn sqrt_below_0_raises_value_error() {
    same_as_cpython(
        "sqrt_below_0_raises_value_error",
        indoc! {"
            from math import sqrt

            print(sqrt(1.0))
            print(sqrt(-1e-300))
        "},
    );
}

#[test]
fn isnan_isinf_and_isfinite_follow_python() {
    same_as_cpython(
        "isnan_isinf_and_isfinite_follow_python",
        indoc! {"
            import math
            from math import isnan, isinf, isfinite

            inf = 1e308 * 10.0
            print(math.isnan(inf - inf), math.isinf(inf - inf), math.isfinite(inf - inf))
            print(isnan(-inf), isinf(-inf), isfinite(-inf))
            print(isnan(1.7e308), isinf(1.7e308), isfinite(-5e-324))
            print(isnan(3.0), isinf(-1073741824.0), math.isnan(-0.0))
        "},
    );
}

/// The `libm` crate can differ from the libm of glibc in the last bit, so
/// the program prints each result to 10 digits.
#[test]
fn the_functions_of_math_from_the_libm_follow_python() {
    same_as_cpython(
        "the_functions_of_math_from_the_libm_follow_python",
        indoc! {"
            import math
            from math import atan2, log

            def show(x: float) -> None:
                print(round(x, 10))

            x = 0.75
            show(math.exp(x))
            show(math.exp2(x))
            show(math.expm1(x))
            show(math.log(x))
            show(math.log2(x))
            show(math.log10(x))
            show(math.log1p(x))
            show(math.sin(x))
            show(math.cos(x))
            show(math.tan(x))
            show(math.asin(x))
            show(math.acos(x))
            show(math.atan(x))
            show(math.sinh(x))
            show(math.cosh(x))
            show(math.tanh(x))
            show(math.asinh(x))
            show(math.acosh(1.0 + x))
            show(math.atanh(x))
            show(math.cbrt(-x))
            show(math.erf(x))
            show(math.erfc(x))
            show(atan2(-1.0, -2.5))
            show(log(100.0, 10.0))
            inf = 1e308 * 10.0
            print(math.exp(-inf), math.atan(inf), math.tanh(-inf), math.asinh(-inf))
            print(math.log(inf), math.erfc(-inf), math.sin(inf - inf))
            print(atan2(0.0, -0.0), atan2(-0.0, -1.0), atan2(inf, -inf), atan2(inf - inf, 1.0))
        "},
    );
}

#[test]
fn the_functions_of_math_from_the_libm_raise_as_in_python() {
    for (name, call) in [
        ("exp_too_large_raises_overflow_error", "math.exp(1000.0)"),
        ("cosh_too_large_raises_overflow_error", "math.cosh(-1000.0)"),
        ("log_of_0_raises_value_error", "math.log(0.0)"),
        ("log10_below_0_raises_value_error", "math.log10(-2.0)"),
        ("log1p_of_minus_1_raises_value_error", "math.log1p(-1.0)"),
        (
            "sin_of_an_infinity_raises_value_error",
            "math.sin(1e308 * 10.0)",
        ),
        ("asin_above_1_raises_value_error", "math.asin(2.0)"),
        ("atanh_of_1_raises_value_error", "math.atanh(1.0)"),
        (
            "log_of_a_base_of_1_raises_zero_division_error",
            "math.log(2.0, 1.0)",
        ),
        (
            "log_of_a_base_of_0_raises_value_error",
            "math.log(2.0, 0.0)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

/// `math.gamma` and `math.lgamma` come from the code of CPython, which calls
/// `exp`, `pow` and `log` of the libm, so the program prints each result to
/// 10 digits.
#[test]
fn gamma_and_lgamma_follow_python() {
    same_as_cpython(
        "gamma_and_lgamma_follow_python",
        indoc! {"
            import math
            from math import gamma, lgamma

            def show(x: float) -> None:
                print(round(x, 10))

            print(gamma(1.0), gamma(5.0), gamma(23.0))
            show(gamma(0.5))
            show(gamma(-2.5))
            show(gamma(7.25))
            show(gamma(170.5) / 1e306)
            show(gamma(-150.5) * 1e262)
            show(lgamma(0.5))
            show(lgamma(-2.5))
            show(lgamma(30.0))
            show(lgamma(1e300) / 1e302)
            inf = 1e308 * 10.0
            print(lgamma(1.0), lgamma(2.0), gamma(-200.5), gamma(1e-30) / 1e30)
            print(gamma(inf), lgamma(inf), lgamma(-inf), gamma(inf - inf), lgamma(inf - inf))
        "},
    );
}

#[test]
fn gamma_and_lgamma_raise_as_in_python() {
    for (name, call) in [
        ("gamma_of_0_raises_value_error", "math.gamma(0.0)"),
        ("gamma_of_minus_0_raises_value_error", "math.gamma(-0.0)"),
        (
            "gamma_of_a_negative_integer_raises_value_error",
            "math.gamma(-3.0)",
        ),
        (
            "gamma_of_minus_inf_raises_value_error",
            "math.gamma(-1e308 * 10.0)",
        ),
        ("gamma_above_171_raises_overflow_error", "math.gamma(172.0)"),
        (
            "gamma_of_a_tiny_float_raises_overflow_error",
            "math.gamma(1e-310)",
        ),
        ("lgamma_of_0_raises_value_error", "math.lgamma(0.0)"),
        (
            "lgamma_of_a_negative_integer_raises_value_error",
            "math.lgamma(-7.0)",
        ),
        (
            "lgamma_too_large_raises_overflow_error",
            "math.lgamma(1e306)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

/// `math.hypot` comes from the code of CPython, which computes it with no
/// call to the libm, so the program prints each result in full.
#[test]
fn hypot_follows_python() {
    same_as_cpython(
        "hypot_follows_python",
        indoc! {"
            import math
            from math import hypot

            inf = 1e308 * 10.0
            print(hypot(3.0, 4.0), hypot(-5.0, 12.0), hypot(0.0, -0.0))
            print(hypot(1.5, 2.25), hypot(0.1, 0.2), hypot(1e308, 1e308), hypot(1e308, 1e308 * 2.0))
            print(hypot(5e-324, 5e-324), hypot(3e-310, 4e-310), hypot(1e-200, 1e200))
            print(math.hypot(inf - inf, -inf), math.hypot(inf - inf, 1.0), math.hypot(2.0, -inf))
            print(hypot(), hypot(-2.5), hypot(-0.0), hypot(inf - inf), hypot(3.0, 4.0, 12.0))
            print(hypot(0.1, 0.2, 0.3), hypot(1e308, 1e308, 1e308), hypot(1.0, inf - inf, -inf))
            print(hypot(1.0, hypot(2.0, 3.0, 4.0), hypot(5.0, 6.0, 7.0, 8.0), 9.0))
        "},
    );
}

#[test]
fn hypot_takes_any_number_of_coordinates() {
    let coordinates = "0.1, ".repeat(600);
    same_as_cpython(
        "hypot_takes_any_number_of_coordinates",
        &format!("import math\n\nprint(math.hypot({coordinates}))\n"),
    );
}

#[test]
fn degrees_and_radians_follow_python() {
    same_as_cpython(
        "degrees_and_radians_follow_python",
        indoc! {"
            import math
            from math import degrees, radians

            print(degrees(math.pi), degrees(1.0), degrees(-0.5), degrees(1e308))
            print(radians(180.0), radians(-90.0), radians(1e-320), math.radians(45.0))
            print(math.degrees(math.radians(30.0)), math.degrees(math.nan))
        "},
    );
}

#[test]
fn nextafter_and_ulp_follow_python() {
    same_as_cpython(
        "nextafter_and_ulp_follow_python",
        indoc! {"
            import math
            from math import nextafter, ulp

            inf = math.inf
            print(nextafter(1.0, 2.0), nextafter(1.0, 0.0), nextafter(0.0, -1.0), nextafter(-0.0, 1.0))
            print(nextafter(5e-324, 0.0), nextafter(1.7976931348623157e308, inf), nextafter(inf, 0.0))
            print(nextafter(2.0, 2.0), nextafter(math.nan, 1.0), nextafter(1.0, math.nan))
            print(ulp(1.0), ulp(-2.0), ulp(0.0), ulp(5e-324), ulp(1.7976931348623157e308), ulp(1e300))
            print(math.ulp(inf), math.ulp(-inf), math.ulp(math.nan))
        "},
    );
}

#[test]
fn ldexp_follows_python() {
    same_as_cpython(
        "ldexp_follows_python",
        indoc! {"
            import math
            from math import ldexp

            print(ldexp(1.0, 2), ldexp(3.0, -1), ldexp(-0.0, 5), ldexp(0.75, 1024))
            print(ldexp(1.0, -1074), ldexp(1.0, -1080), ldexp(-1.5, -1075), ldexp(5e-324, 1074))
            print(ldexp(0.0, 1073741823), ldexp(1.0, -1073741824), ldexp(1e-300, 1000))
            print(ldexp(math.inf, -5), ldexp(-math.inf, 5), ldexp(math.nan, 1), ldexp(2.0, -1073741824))
        "},
    );
}

#[test]
fn ldexp_too_large_raises_overflow_error() {
    for (name, call) in [
        (
            "ldexp_of_1024_raises_overflow_error",
            "math.ldexp(1.0, 1024)",
        ),
        (
            "ldexp_of_the_greatest_int_raises_overflow_error",
            "math.ldexp(-0.5, 1073741823)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn remainder_follows_python() {
    same_as_cpython(
        "remainder_follows_python",
        indoc! {"
            import math
            from math import remainder

            inf = math.inf
            print(remainder(5.0, 2.0), remainder(7.0, 2.0), remainder(-5.0, 2.0), remainder(5.5, -2.0), remainder(-0.0, 1.0))
            print(remainder(10.0, 3.0), remainder(11.0, 3.0), remainder(1e308, 3.0), remainder(5e-324, 1e-323))
            print(remainder(0.1, 0.03), remainder(3.0, 1.5), remainder(4.5, 1.5))
            print(remainder(7.0, inf), remainder(-7.0, -inf), remainder(math.nan, 0.0), remainder(1.0, math.nan))
        "},
    );
}

#[test]
fn remainder_raises_as_in_python() {
    for (name, call) in [
        (
            "remainder_by_0_raises_value_error",
            "math.remainder(1.0, 0.0)",
        ),
        (
            "remainder_of_an_infinity_raises_value_error",
            "math.remainder(-math.inf, 2.0)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn pow_follows_python() {
    same_as_cpython(
        "pow_follows_python",
        indoc! {"
            import math
            from math import pow

            inf = math.inf
            nan = math.nan
            print(pow(2.0, 10.0), pow(2.0, -1.0), pow(-2.0, 3.0), pow(-8.0, 1 / 3 * 3.0), pow(0.0, 0.0), pow(0.0, 5.0))
            print(pow(10.0, -400.0), pow(1.1, 0.5), pow(-0.0, 3.0), pow(-0.0, 2.5))
            print(pow(nan, 0.0), pow(nan, 1.0), pow(1.0, nan), pow(2.0, nan), pow(-1.0, inf), pow(-1.0, -inf))
            print(pow(inf, 3.0), pow(-inf, 3.0), pow(-inf, 2.0), pow(-inf, 0.5), pow(-inf, -3.0), pow(-inf, -2.0))
            print(pow(inf, 0.0), pow(inf, -1.0), pow(0.5, inf), pow(2.0, inf), pow(0.5, -inf), pow(-2.0, -inf))
            print(pow(0.0, inf), pow(0.0, -inf), pow(-0.0, -inf))
        "},
    );
}

#[test]
fn pow_raises_as_in_python() {
    for (name, call) in [
        (
            "pow_of_0_to_a_negative_power_raises_value_error",
            "math.pow(0.0, -1.0)",
        ),
        (
            "pow_of_minus_0_to_a_negative_power_raises_value_error",
            "math.pow(-0.0, -3.0)",
        ),
        (
            "pow_of_a_negative_to_a_fraction_raises_value_error",
            "math.pow(-1.0, 0.5)",
        ),
        (
            "pow_too_large_raises_overflow_error",
            "math.pow(10.0, 400.0)",
        ),
        (
            "pow_of_a_negative_too_large_raises_overflow_error",
            "math.pow(-10.0, 401.0)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn fma_follows_python() {
    same_as_cpython(
        "fma_follows_python",
        indoc! {"
            import math
            from math import fma

            inf = math.inf
            print(fma(2.0, 3.0, 4.0), fma(0.1, 10.0, -1.0), fma(1e308, 10.0, -1e308 * 10.0), fma(-0.0, 0.0, 0.0))
            print(fma(1e-300, 1e-300, 0.0), fma(inf, 2.0, 1.0), fma(inf, 1.0, inf))
            print(fma(math.nan, 0.0, 1.0), fma(inf, 0.0, math.nan), fma(1.0, 1.0, -inf))
        "},
    );
}

#[test]
fn fma_raises_as_in_python() {
    for (name, call) in [
        (
            "fma_too_large_raises_overflow_error",
            "math.fma(1e308, 10.0, 0.0)",
        ),
        (
            "fma_of_inf_times_0_raises_value_error",
            "math.fma(math.inf, 0.0, 1.0)",
        ),
        (
            "fma_of_inf_minus_inf_raises_value_error",
            "math.fma(math.inf, 1.0, -math.inf)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn isclose_follows_python() {
    same_as_cpython(
        "isclose_follows_python",
        indoc! {"
            import math
            from math import isclose

            inf = math.inf
            print(isclose(1.0, 1.0), isclose(1.0, 1.0 + 1e-10), isclose(1.0, 1.0 + 1e-8), isclose(0.0, 1e-300))
            print(isclose(inf, inf), isclose(-inf, inf), isclose(inf, 1e308), isclose(math.nan, math.nan))
            print(isclose(1.0, 1.1, rel_tol=0.1), isclose(1.0, 1.2, rel_tol=0.1), isclose(0.0, 1e-10, abs_tol=1e-9))
            print(isclose(100.0, 101.0, abs_tol=0.5, rel_tol=0.01), isclose(1.0, 2.0, rel_tol=inf))
            print(math.isclose(1.0, 2.0, abs_tol=math.nan), isclose(-0.0, 0.0, rel_tol=0.0))
        "},
    );
}

#[test]
fn isclose_evaluates_the_tolerances_in_order() {
    same_as_cpython(
        "isclose_evaluates_the_tolerances_in_order",
        indoc! {"
            import math

            def tolerance(name: str, value: float) -> float:
                print(name)
                return value

            print(math.isclose(1.0, 1.5, abs_tol=tolerance('abs', 0.0), rel_tol=tolerance('rel', 0.5)))
        "},
    );
}

/// `isclose` converts `rel_tol` before `abs_tol`, and `log` takes the
/// logarithm of `x` before it converts the base.
#[test]
fn isclose_and_log_convert_their_arguments_as_cpython() {
    succeeds_as_cpython(
        "isclose_and_log_convert_their_arguments_as_cpython",
        indoc! {"
            import math

            class P:
                def __init__(self, n: str, v: float = 1.0) -> None:
                    self.n = n
                    self.v = v

                def __float__(self) -> float:
                    print('float', self.n)
                    return self.v
            class K:
                def __float__(self) -> float:
                    raise KeyError('k')
            def arg(s: str) -> float:
                print('arg', s)
                return 1.0
            print(math.isclose(1.0, 1.0, abs_tol=P('abs'), rel_tol=P('rel')))
            print(math.isclose(P('a'), P('b'), rel_tol=P('rel'), abs_tol=P('abs')))
            print(math.isclose(P('a'), P('b'), abs_tol=P('abs')))
            print(1)
            print(math.isclose(arg('a'), 1.0, abs_tol=arg('abs'), rel_tol=arg('rel')))
            for a, b in ((P('x', 0.0), P('base')), (P('x', 4.0), P('base', 2.0)), (P('x', 4.0), P('base', 1.0)), (P('x', 4.0), P('base', -1.0))):
                try:
                    print(math.log(a, b))
                except (ValueError, ZeroDivisionError) as e:
                    print(type(e).__name__, e)
            try:
                print(math.log(-1.0, K()))
            except (ValueError, KeyError) as e:
                print(type(e).__name__, e)
        "},
    );
}

#[test]
fn isclose_with_a_negative_tolerance_raises_value_error() {
    for (name, call) in [
        (
            "isclose_with_a_negative_rel_tol_raises_value_error",
            "math.isclose(1.0, 1.0, rel_tol=-1.0)",
        ),
        (
            "isclose_with_a_negative_abs_tol_raises_value_error",
            "math.isclose(1.0, 2.0, abs_tol=-0.5)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn isqrt_follows_python() {
    same_as_cpython(
        "isqrt_follows_python",
        indoc! {"
            import math
            from math import isqrt

            print(isqrt(0), isqrt(1), isqrt(2), isqrt(3), isqrt(4), isqrt(15), isqrt(16))
            print(isqrt(1073741823), isqrt(1073676288), isqrt(1073676289), isqrt(1073676290), math.isqrt(99))
        "},
    );
}

#[test]
fn isqrt_of_a_negative_int_raises_value_error() {
    same_as_cpython(
        "isqrt_of_a_negative_int_raises_value_error",
        indoc! {"
            import math

            print(math.isqrt(-1))
        "},
    );
}

#[test]
fn lcm_follows_python() {
    same_as_cpython(
        "lcm_follows_python",
        indoc! {"
            import math
            from math import lcm

            print(lcm(), lcm(-4), lcm(4, 6), lcm(-4, 6), lcm(0, 5), lcm(3, 4, 5))
            print(lcm(32768, 32767), lcm(1073741823, 1), lcm(-1073741823, 3), math.lcm(6, 10, 15))
            print(lcm(1073741823, 1073741822, 0), lcm(65536, 65535, 65533, 0, 7), lcm(0, 1073741823))
        "},
    );
}

#[test]
fn lcm_that_does_not_fit_stops_the_program() {
    for (case, args) in [
        ("two", "32768, 32769"),
        ("four", "65536, 65535, 65533, 7"),
        ("the_least_int", "-1073741824, 1"),
    ] {
        let name = format!("lcm_of_{case}_stops_the_program");
        let output = run(
            &name,
            &formatdoc! {"
                import math

                print(math.lcm({args}))
            "},
        );
        let carets = "^".repeat(args.len() + 2);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "Traceback (most recent call last):\n  \
                 File \"{}\", line 3, in <module>\n    \
                 print(math.lcm({args}))\n          ~~~~~~~~{carets}\n\
                 spython: the result of lcm does not fit in an int, \
                 which goes from -1073741824 to 1073741823\n",
                path(&name, "py").display(),
            ),
            "stderr"
        );
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

#[test]
fn comb_and_perm_follow_python() {
    same_as_cpython(
        "comb_and_perm_follow_python",
        indoc! {"
            import math
            from math import comb, perm

            print(comb(5, 2), comb(5, 0), comb(5, 5), comb(5, 7), comb(0, 0), comb(32, 16), comb(32, 17))
            print(comb(1073741823, 1), comb(1073741823, 1073741822), comb(46341, 2))
            print(perm(5, 2), perm(5, 0), perm(5, 5), perm(5, 7), perm(0, 0), perm(12, 12), perm(5))
            print(perm(1073741823, 1), perm(32768, 2), perm(0), math.perm(12), math.comb(60, 6))
        "},
    );
}

#[test]
fn comb_and_perm_raise_as_in_python() {
    for (name, call) in [
        (
            "comb_of_a_negative_n_raises_value_error",
            "math.comb(-1, -1)",
        ),
        (
            "comb_of_a_negative_k_raises_value_error",
            "math.comb(1, -1)",
        ),
        (
            "perm_of_a_negative_n_raises_value_error",
            "math.perm(-1, 2)",
        ),
        (
            "perm_of_a_negative_k_raises_value_error",
            "math.perm(3, -2)",
        ),
        ("perm_of_a_negative_int_raises_value_error", "math.perm(-1)"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

#[test]
fn comb_and_perm_that_do_not_fit_stop_the_program() {
    for (case, func, args) in [
        ("comb_of_33", "comb", "33, 16"),
        ("comb_of_the_greatest_int", "comb", "1073741823, 2"),
        ("perm_of_13", "perm", "13, 12"),
        ("perm_of_32769", "perm", "32769, 2"),
    ] {
        let name = format!("{case}_stops_the_program");
        let output = run(
            &name,
            &formatdoc! {"
                import math

                print(math.{func}({args}))
            "},
        );
        let carets = "^".repeat(args.len() + 2);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "Traceback (most recent call last):\n  \
                 File \"{}\", line 3, in <module>\n    \
                 print(math.{func}({args}))\n          ~~~~~~~~~{carets}\n\
                 spython: the result of {func} does not fit in an int, \
                 which goes from -1073741824 to 1073741823\n",
                path(&name, "py").display(),
            ),
            "stderr"
        );
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

/// `frexp` and `modf` give a tuple with every bit of the number, for a
/// subnormal, the largest `float`, a zero with its sign, an infinity and
/// NaN too.
#[test]
fn frexp_and_modf_follow_python() {
    same_as_cpython(
        "frexp_and_modf_follow_python",
        indoc! {"
            import math
            from math import frexp

            for v in [0.0, -0.0, 1.0, -3.5, 1e-310, 5e-324, -5e-324, 1e308, 0.1, 0.75]:
                print(v, math.frexp(v), math.modf(v))
            for v in [1.7976931348623157e308, 2.0**-1022, 123456.789, math.inf, -math.inf, math.nan]:
                print(v, math.frexp(v), math.modf(v))
            print(frexp(8.0), math.modf(-7.0))
            m, e = math.frexp(10.0)
            print(math.ldexp(m, e))
        "},
    );
}

#[test]
fn a_function_of_math_takes_a_union_of_numbers() {
    same_as_cpython(
        "a_function_of_math_takes_a_union_of_numbers",
        indoc! {"
            import math


            def show(x: int | float, n: int | bool) -> None:
                print(math.floor(x), math.ceil(x), math.trunc(x), math.fabs(x))
                print(math.factorial(n), math.floor(n), math.fabs(n))


            show(2.5, True)
            show(4, 3)
            show(-1.5, False)
        "},
    );
}

/// The cases of `testFsum` of CPython, with the rounding across partials,
/// a sum that cancels, the infinities and NaN, and items of each number type.
/// The sign of a NaN shows in `copysign`. CPython keeps the NaN of the
/// argument, and the `fmod` of glibc gives a NaN with the sign set for an
/// infinite dividend.
#[test]
fn a_nan_keeps_the_sign_that_cpython_gives() {
    same_as_cpython(
        "a_nan_keeps_the_sign_that_cpython_gives",
        indoc! {"
            import math


            def sign(x: float) -> float:
                return math.copysign(1.0, x)


            inf = 1e308 * 10.0
            for n in [inf - inf, abs(inf - inf)]:
                for x, y in [(inf, 2.0), (-inf, 2.0), (n, 2.0), (2.0, n), (inf, n)]:
                    q, r = divmod(x, y)
                    print(sign(x % y), sign(x // y), sign(q), sign(r))
                print(sign(math.fmod(n, 2.0)), sign(math.fmod(2.0, n)), sign(math.remainder(n, 2.0)))
                print(sign(math.log(n)), sign(math.log(n, 10.0)), sign(math.log2(n)), sign(math.log10(n)))
                print(sign(math.log1p(n)), sign(math.gamma(n)), sign(math.lgamma(n)), sign(math.exp(n)))
                print(sign(math.sqrt(n)), sign(math.sin(n)), sign(math.atan2(n, 1.0)), sign(math.pow(n, 2.0)))
                print(sign(math.erf(n)), sign(math.hypot(n, 1.0)), sign(math.floor(1.0) * n))
                print(sign(math.expm1(n)), sign(math.cos(n)), sign(math.tan(n)), sign(math.asin(n)))
                print(sign(math.acos(n)), sign(math.atan(n)), sign(math.sinh(n)), sign(math.cosh(n)))
                print(sign(math.asinh(n)), sign(math.acosh(n)), sign(math.atanh(n)), sign(math.cbrt(n)))
                print(sign(math.erfc(n)))
            values = [inf - inf, abs(inf - inf), 1.0, 0.0, inf]
            for x in values:
                for y in values:
                    print(sign(math.nextafter(x, y)), sign(math.pow(x, y)), sign(math.remainder(x, y) if x < inf and y != 0.0 else 0.0))
                    for z in values:
                        invalid = x * y != x * y and x == x and y == y
                        if not invalid or z != z:
                            print(sign(math.fma(x, y, z)))
            for x in values[:2]:
                print(sign(math.exp2(x)), sign(math.tanh(x)), sign(math.ulp(x)), sign(math.ldexp(x, 2)))
            print(sign(float.fromhex('nan')), sign(float.fromhex('-nan')), sign(float.fromhex('+nan')))
            print(sign(float('nan')), sign(float('-nan')))
        "},
    );
}

#[test]
fn fsum_of_a_generator_takes_the_values_up_to_the_overflow() {
    for (name, items) in [
        (
            "fsum_of_a_generator_takes_the_values_up_to_the_overflow",
            "[1e308, 1e308, 2.0]",
        ),
        ("fsum_of_a_generator_takes_every_value", "[0.1, 0.2, 0.3]"),
        (
            "fsum_of_a_generator_of_infinities_raises",
            "[math.inf, -math.inf, 1.0]",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math


                def show(x: float) -> float:
                    print(x)
                    return x


                print(math.fsum(show(x) for x in {items}))
            "},
        );
    }
}

#[test]
fn fsum_follows_python() {
    same_as_cpython(
        "fsum_follows_python",
        indoc! {"
            import math
            from math import fsum

            def seen(x: float) -> float:
                print('seen', x)
                return x

            empty: list[float] = []
            print(fsum(empty), fsum([-0.0]), fsum([0.1] * 10), sum([0.1] * 10))
            print(fsum([1e-16, 1.0, 1e16]), fsum([1e100, 1.0, -1e100, 1e-100, 1e50, -1.0, -1e50]))
            print(fsum([2.0**53, -0.5, -2.0**-54]), fsum([2.0**53, 1.0, 2.0**-100]))
            print(fsum([1.7e308, -1.7e308, 1e292]), fsum([1, 2, True, 0.5]), fsum(range(5)))
            print(fsum([math.inf, 1.0, math.inf]), fsum([-math.inf, 1e308, 1e308]), fsum([math.nan, 1.0]))
            print(fsum((1.0, 2)), fsum({'a': 0.25}.values()), fsum(x / 10 for x in range(10)))
            print(fsum(map(seen, [1e16, 1.0, 1e-16])))
        "},
    );
}

#[test]
fn fsum_raises_as_in_python() {
    for (name, call) in [
        (
            "fsum_of_an_overflow_raises_overflow_error",
            "math.fsum([1e308, 1e308])",
        ),
        (
            "fsum_of_both_infinities_raises_value_error",
            "math.fsum([math.inf, 1.0, -math.inf])",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import math

                print({call})
            "},
        );
    }
}

/// The product stays an `int` up to the first `float`, as the fast paths of
/// `math_prod` keep it, and an empty iterable gives `start` itself.
#[test]
fn prod_follows_python() {
    same_as_cpython(
        "prod_follows_python",
        indoc! {"
            import math
            from math import prod

            def seen(x: int) -> int:
                print('seen', x)
                return x

            def start() -> float:
                print('start')
                return 0.5

            empty: list[int] = []
            print(prod(empty), prod(empty, start=2.5), prod(empty, start=True), prod([True, True]))
            print(prod([2, 3, 4]), prod([2, 0.5, 3]), prod([1e308, 10.0]), prod([-0.0, 2]))
            print(prod((2, 3), start=-1), prod([2, 3], start=1.5), prod(range(1, 6)), prod('ab' == 'ab' for _ in [1]))
            print(prod({'a': 2.5, 'b': 4.0}.values()), prod([math.inf, 0.0]), prod([3], start=False))
            print(math.prod(map(seen, [2, 3]), start=start()))
            print(prod((seen(x) for x in [5, 7]), start=start()))
        "},
    );
}

#[test]
fn prod_of_ints_stops_at_the_int_limit() {
    stops_at_the_int_limit(
        "prod_of_ints_stops_at_the_int_limit",
        indoc! {"
            import math

            print(math.prod([1 << 20, 1 << 20]))
        "},
        "",
        3,
        "    print(math.prod([1 << 20, 1 << 20]))\n          ~~~~~~~~~^^^^^^^^^^^^^^^^^^^^\n",
        "1099511627776",
    );
}

/// The paths of `math_sumprod_impl`, an `int` sum for a first run of pairs
/// of `int`s, a sum of triple length for pairs with a `float`, and the plain
/// sum after a pair of another kind or a sum that is not finite.
#[test]
fn sumprod_follows_python() {
    same_as_cpython(
        "sumprod_follows_python",
        indoc! {"
            import math
            from math import sumprod

            def seen(x: int) -> int:
                print('seen', x)
                return x

            def fseen(x: float) -> float:
                print('fseen', x)
                return x

            empty: list[int] = []
            print(sumprod(empty, empty), sumprod([1, 2, 3], [4, 5, 6]), sumprod([True, True], [3, 4]))
            print(sumprod([0.1] * 10, [0.1] * 10), sum(x * y for x, y in zip([0.1] * 10, [0.1] * 10)))
            print(sumprod([1e100, 1.0, -1e100], [1.0, 1.0, 1.0]), sumprod([1.5, 2], [2, True]))
            print(sumprod([1, 2, 0.5, 3], [1, 1, 0.25, 2]), sumprod([0.5, 1, 1], [0.5, 2, 3]))
            print(sumprod([1e308, 1e308, -1e308], [10.0, 1.0, 10.0]), sumprod([math.inf, 1.0], [2.0, 3.0]))
            print(sumprod([math.inf, 2.0], [0.0, 1.0]), sumprod([1e200, 1e200], [1e200, -1e200]))
            print(sumprod((1, 2), range(2)), sumprod({'a': 2.5}.values(), [4]), sumprod([2.0**-600], [2.0**-600]))
            print(sumprod([1e-300, 1.0], [1e-300, 2.0**-1000]), sumprod([3.0, 1e16], [1e16, 3.0]))
            print(sumprod(map(seen, [1, 2]), map(fseen, [0.5, 0.25])))
        "},
    );
}

#[test]
fn sumprod_of_iterables_of_two_lengths_raises_value_error() {
    same_as_cpython(
        "sumprod_of_iterables_of_two_lengths_raises_value_error",
        indoc! {"
            import math

            def seen(x: int) -> int:
                print('seen', x)
                return x

            print(math.sumprod(map(seen, [1, 2, 3]), [1]))
        "},
    );
}

#[test]
fn the_functions_of_math_take_generators() {
    same_as_cpython(
        "the_functions_of_math_take_generators",
        indoc! {"
            import math


            def it(s: str, n: int) -> int:
                print(s, n)
                return n


            print(math.sumprod((it('p', x) for x in [1, 2, 3]), (it('q', x) for x in [4, 5, 6])))
            print(
                math.prod((it('p', x) for x in [1, 2]), start=it('s', 3)),
                math.fsum(x / 10 for x in range(11)),
            )
            print(math.dist((it('p', x) for x in [1, 2]), (it('q', x) for x in [4, 6])))
            print(math.sumprod((it('p', x) for x in [1, 2, 3]), (it('q', x) for x in [4])))
        "},
    );
}

/// `math.dist` of points of each length, with subnormal and huge
/// coordinates, an infinity and a NaN, and the order of the items of two
/// iterators and of two generators, which CPython takes in full one after
/// the other.
#[test]
fn dist_follows_python() {
    same_as_cpython(
        "dist_follows_python",
        indoc! {"
            import math
            from math import dist

            def seen(x: int) -> int:
                print('seen', x)
                return x

            def point(name: str) -> list[int]:
                print('point', name)
                return [1, 2]

            empty: list[float] = []
            print(dist(empty, empty), dist([1.0], [4.5]), dist((0, 0), (3, 4)), dist([1, 2, 3], [4.0, 6, 3]))
            print(dist([1e308, -1e308], [-1e308, 1e308]), dist([1e-320, 0.0], [0.0, 3e-320]), dist([True], [False]))
            print(dist([math.inf, math.nan], [0.0, 1.0]), math.copysign(1.0, dist([math.nan, 1.0], [0.0, 2.0])))
            print(dist([0.1, 0.2, 0.3], [0.4, 0.5, 0.6]), dist(range(5), [2.5] * 5), dist([2.0**-1074, 0.0], [0.0, 2.0**-1074]))
            print(dist(map(seen, [1, 2]), map(seen, [3, 4])))
            print(dist((seen(x) for x in point('p')), (seen(x) for x in point('q'))))
            xs = [float(i) / 7 for i in range(600)]
            print(dist(xs, list(reversed(xs))))
        "},
    );
}

#[test]
fn dist_of_points_of_two_lengths_raises_value_error() {
    same_as_cpython(
        "dist_of_points_of_two_lengths_raises_value_error",
        indoc! {"
            import math

            print(math.dist([1.0, 2.0], (1, 2, 3)))
        "},
    );
}

/// `dist` makes a tuple of each point, which asks for the length, and
/// `sumprod` takes the two iterators first.
#[test]
fn dist_takes_the_items_of_p_before_the_iterator_of_q() {
    succeeds_as_cpython(
        "dist_takes_the_items_of_p_before_the_iterator_of_q",
        indoc! {"
            import math

            class Items:
                def __init__(self, n: str, m: int = 2) -> None:
                    self.n = n
                    self.i = 0
                    self.m = m
                def __iter__(self) -> 'Items':
                    print('iter', self.n)
                    return self
                def __next__(self) -> float:
                    if self.i == self.m:
                        raise StopIteration
                    self.i += 1
                    print('item', self.n)
                    return 1.0
            class L(Items):
                def __len__(self) -> int:
                    print('len', self.n)
                    return 2
                def __iter__(self) -> 'L':
                    print('iter', self.n)
                    return self

            print(math.dist(Items('p'), Items('q')))
            print(math.dist(L('p'), L('q')))
            try:
                print(math.dist(L('p'), L('q', 3)))
            except ValueError as e:
                print(e)
            print(math.sumprod(L('p'), L('q')))
        "},
    );
}
