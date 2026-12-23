/// `Debug` for a type that holds widgets or callbacks: its name and at most one field.
#[macro_export]
macro_rules! opaque_debug {
    ($name:ident<$($lifetime:lifetime),+> $(, $field:ident)?) => {
        $crate::opaque_debug!(@write [$($lifetime),+] $name $(, $field)?);
    };
    ($name:ident<$($lifetime:lifetime,)* $($generic:ident),+> $(, $field:ident)?) => {
        $crate::opaque_debug!(@write [$($lifetime,)* $($generic),+] $name $(, $field)?);
    };
    ($name:ident $(, $field:ident)?) => {
        $crate::opaque_debug!(@write [] $name $(, $field)?);
    };
    (@write $generics:tt $name:ident $(, $field:ident)?) => {
        $crate::opaque_debug!(@imp $generics $generics $name $(, $field)?);
    };
    (@imp [$($declared:tt)*] [$($used:tt)*] $name:ident $(, $field:ident)?) => {
        impl<$($declared)*> ::std::fmt::Debug for $name<$($used)*> {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.debug_struct(stringify!($name))
                    $(.field(stringify!($field), &self.$field))?
                    .finish_non_exhaustive()
            }
        }
    };
}

#[cfg(test)]
mod tests {
    struct Row<'a, M> {
        name: &'a str,
        hidden: M,
    }

    crate::opaque_debug!(Row<'a, M>, name);

    #[test]
    fn shows_only_the_named_field() {
        let row = Row {
            name: "shown",
            hidden: "secret",
        };
        assert_eq!(format!("{row:?}"), r#"Row { name: "shown", .. }"#);
        assert_eq!(row.hidden, "secret");
    }
}
